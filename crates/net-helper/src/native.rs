//! Experimental native primitive, not reachable from the executable or desktop.
//! Do not use until a trusted helper independently verifies live preflight,
//! permissions, adapter identity, routes/DHCP, and crash/expiry behavior.
use super::{Cleanup, Trial, LEASE_SECONDS};
use crate::adapt_watchdog::Dad;
use windows_sys::{
    core::GUID,
    Win32::{
        NetworkManagement::{
            IpHelper::{
                ConvertInterfaceGuidToLuid, CreateUnicastIpAddressEntry,
                DeleteUnicastIpAddressEntry, GetUnicastIpAddressEntry,
                InitializeUnicastIpAddressEntry, MIB_UNICASTIPADDRESS_ROW,
            },
            Ndis::NET_LUID_LH,
        },
        Networking::WinSock::{
            IpDadStateDuplicate, IpDadStatePreferred, IpDadStateTentative, AF_INET, IN_ADDR,
            IN_ADDR_0, SOCKADDR_IN,
        },
    },
};

/// Distinguish refusal before a create attempt from an uncertain outcome
/// after invoking the OS mutation. Never automatically retry the latter.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CreateError {
    NotAttempted(u32),
    OutcomeUnknown(u32),
}

pub struct Receipt {
    row: MIB_UNICASTIPADDRESS_ROW,
    creation: i64,
}

fn guid(value: uuid::Uuid) -> GUID {
    let (data1, data2, data3, data4) = value.as_fields();
    GUID {
        data1,
        data2,
        data3,
        data4: *data4,
    }
}

fn row_for(trial: &Trial) -> Result<MIB_UNICASTIPADDRESS_ROW, u32> {
    trial.validate().map_err(|_| 87u32)?;
    let mut luid: NET_LUID_LH = unsafe { std::mem::zeroed() };
    let id = guid(trial.adapter_guid);
    let result = unsafe { ConvertInterfaceGuidToLuid(&id, &mut luid) };
    if result != 0 {
        return Err(result);
    }
    let mut row: MIB_UNICASTIPADDRESS_ROW = unsafe { std::mem::zeroed() };
    unsafe {
        InitializeUnicastIpAddressEntry(&mut row);
    }
    row.InterfaceLuid = luid;
    row.Address.Ipv4 = SOCKADDR_IN {
        sin_family: AF_INET,
        sin_port: 0,
        sin_addr: IN_ADDR {
            S_un: IN_ADDR_0 {
                S_addr: u32::from_ne_bytes(trial.address.octets()),
            },
        },
        sin_zero: [0; 8],
    };
    row.OnLinkPrefixLength = trial.prefix;
    row.ValidLifetime = LEASE_SECONDS;
    row.PreferredLifetime = LEASE_SECONDS;
    row.SkipAsSource = true.into();
    // Initialization does not opt in to optimistic DAD.
    Ok(row)
}

/// # Safety
/// Caller must be a trusted elevated helper, independently enforce all
/// policy/preflight and serialize mutations; this primitive alone is not safe
/// to expose to IPC. Successful create without read-back may leave a temporary
/// lease until OS expiry; caller must report unknown outcome, not retry.
pub unsafe fn create_trial(trial: &Trial) -> Result<Receipt, CreateError> {
    let row = row_for(trial).map_err(CreateError::NotAttempted)?;
    let mut existing = row;
    let status = unsafe { GetUnicastIpAddressEntry(&mut existing) };
    if status == 0 {
        return Err(CreateError::NotAttempted(5010));
    }
    if status != 1168 {
        return Err(CreateError::NotAttempted(status));
    }
    let status = unsafe { CreateUnicastIpAddressEntry(&row) };
    if status != 0 {
        return Err(CreateError::OutcomeUnknown(status));
    }
    let mut actual = row;
    let status = unsafe { GetUnicastIpAddressEntry(&mut actual) };
    if status != 0 {
        return Err(CreateError::OutcomeUnknown(status));
    }
    if actual.CreationTimeStamp == 0
        || actual.ValidLifetime > LEASE_SECONDS
        || actual.PreferredLifetime > actual.ValidLifetime
        || actual.SkipAsSource != row.SkipAsSource
        || actual.OnLinkPrefixLength != trial.prefix
    {
        return Err(CreateError::OutcomeUnknown(13));
    }
    Ok(Receipt {
        creation: actual.CreationTimeStamp,
        row: actual,
    })
}

impl Receipt {
    pub fn dad_state(&self) -> Result<Dad, u32> {
        let mut actual = self.row;
        let status = unsafe { GetUnicastIpAddressEntry(&mut actual) };
        if status != 0 {
            return Err(status);
        }
        if actual.CreationTimeStamp != self.creation
            || actual.OnLinkPrefixLength != self.row.OnLinkPrefixLength
            || actual.ValidLifetime > LEASE_SECONDS
            || actual.PreferredLifetime > actual.ValidLifetime
            || actual.SkipAsSource != self.row.SkipAsSource
        {
            return Err(13);
        }
        if actual.ValidLifetime == 0 || actual.PreferredLifetime == 0 {
            return Ok(Dad::Invalid);
        }
        Ok(if actual.DadState == IpDadStatePreferred {
            Dad::Preferred
        } else if actual.DadState == IpDadStateTentative {
            Dad::Tentative
        } else if actual.DadState == IpDadStateDuplicate {
            Dad::Duplicate
        } else {
            Dad::Invalid
        })
    }

    pub fn dad_preferred(&self) -> Result<bool, u32> {
        self.dad_state().map(|state| state == Dad::Preferred)
    }

    /// Best-effort identity check; Windows does not offer atomic conditional delete.
    pub fn rollback(&self) -> Cleanup {
        let mut actual = self.row;
        let status = unsafe { GetUnicastIpAddressEntry(&mut actual) };
        if status == 1168 {
            return Cleanup::Absent;
        }
        if status != 0 {
            return Cleanup::Unknown;
        }
        if actual.CreationTimeStamp != self.creation
            || actual.OnLinkPrefixLength != self.row.OnLinkPrefixLength
            || actual.ValidLifetime > LEASE_SECONDS
            || actual.SkipAsSource != self.row.SkipAsSource
        {
            return Cleanup::IdentityChanged;
        }
        if unsafe { DeleteUnicastIpAddressEntry(&actual) } != 0 {
            return Cleanup::Unknown;
        }
        let mut check = self.row;
        if unsafe { GetUnicastIpAddressEntry(&mut check) } == 1168 {
            Cleanup::Removed
        } else {
            Cleanup::Unknown
        }
    }
}
