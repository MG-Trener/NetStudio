//! Typed Pktmon argument previews only. No command runner and no OS changes.
//! All names and paths are derived from one helper-owned session. Never
//! accept caller argv, arbitrary output paths or unscoped filter removal.
use crate::pktmon_session::{Phase, Session};
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    WrongPhase,
    InvalidDirectory,
    InvalidPlan,
    UnverifiedFilterRemoval,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Preview {
    pub arguments: Vec<String>,
    pub working_directory: PathBuf,
}

fn preview(
    session: &Session,
    directory: &Path,
    arguments: Vec<String>,
) -> Result<Preview, Refusal> {
    // This is NOT a verified protected path. The future trusted installer
    // and helper must establish ACLs, file identity and non-reparse paths.
    if !directory.is_absolute() || !directory.ends_with(session.identity().id.simple().to_string())
    {
        return Err(Refusal::InvalidDirectory);
    }
    Ok(Preview {
        arguments,
        working_directory: directory.to_path_buf(),
    })
}

fn replace_placeholder(
    mut args: Vec<String>,
    placeholder: &str,
    value: &str,
) -> Result<Vec<String>, Refusal> {
    let mut count = 0;
    for arg in &mut args {
        if arg == placeholder {
            *arg = value.to_owned();
            count += 1;
        }
    }
    if count != 1 {
        return Err(Refusal::InvalidPlan);
    }
    Ok(args)
}

/// Separate phase-specific functions intentionally do not provide an
/// executable path. A Preview is not a permission to execute any command.
pub fn add_filter(session: &Session, directory: &Path) -> Result<Preview, Refusal> {
    if session.phase() != Phase::AddingFilter {
        return Err(Refusal::WrongPhase);
    }
    let args = replace_placeholder(
        session.plan().filter_arguments.clone(),
        "<owned-filter>",
        &session.identity().filter,
    )?;
    preview(session, directory, args)
}
pub fn start(session: &Session, directory: &Path) -> Result<Preview, Refusal> {
    if session.phase() != Phase::Starting {
        return Err(Refusal::WrongPhase);
    }
    let args = replace_placeholder(
        session.plan().capture_arguments.clone(),
        "<owned-etl>",
        &session.identity().etl_basename,
    )?;
    preview(session, directory, args)
}
pub fn stop(session: &Session, directory: &Path) -> Result<Preview, Refusal> {
    if session.phase() != Phase::Stopping {
        return Err(Refusal::WrongPhase);
    }
    preview(session, directory, vec!["stop".into()])
}

/// The exact named removal syntax and filter identity must be confirmed
/// on the actual Windows build. Do not provide a fallback to remove-all.
pub fn remove_filter(session: &Session, _directory: &Path) -> Result<Preview, Refusal> {
    if session.phase() != Phase::RemovingFilter {
        return Err(Refusal::WrongPhase);
    }
    Err(Refusal::UnverifiedFilterRemoval)
}
/// Conversion after verified stop AND filter cleanup, fixed relative output.
/// Before running, verify ETL identity, regular file, bounded size and absent
/// destination in the protected directory. No live session reads.
pub fn convert(session: &Session, directory: &Path) -> Result<Preview, Refusal> {
    if session.phase() != Phase::Finished || !session.capture_verified() {
        return Err(Refusal::WrongPhase);
    }
    let args = vec![
        "etl2pcap".into(),
        session.identity().etl_basename.clone(),
        "--out".into(),
        format!("{}.pcapng", session.identity().id.simple()),
        "--component-id".into(),
        session.plan().component_id.to_string(),
    ];
    preview(session, directory, args)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pktmon_session::{Baseline, Evidence};
    use netstudio_core::capture_plan::{Protocol, Request};
    use Evidence::Verified as V;
    fn session() -> Session {
        Session::new(
            Request {
                component_id: 4,
                target: "192.0.2.10".parse().unwrap(),
                protocol: Protocol::Tcp,
                port: Some(9507),
                duration_seconds: 30,
                file_size_mb: 16,
                packet_bytes: 128,
                authorized: true,
            },
            0,
        )
        .unwrap()
    }
    fn dir(s: &Session) -> PathBuf {
        std::env::temp_dir().join(s.identity().id.simple().to_string())
    }
    fn baseline() -> Baseline {
        Baseline {
            exclusive_lock: true,
            idle: V,
            empty_filters: V,
            component: V,
            private_output: V,
            watchdog_armed: true,
            durable_intent: true,
        }
    }
    #[test]
    fn exact_phase_and_single_session_names() {
        let mut s = session();
        let d = dir(&s);
        assert_eq!(start(&s, &d), Err(Refusal::WrongPhase));
        s.arm(0, baseline()).unwrap();
        let a = add_filter(&s, &d).unwrap();
        assert_eq!(a.arguments[2], s.identity().filter);
        assert!(add_filter(&s, Path::new("relative")).is_err());
        s.filter_added(1, V, V).unwrap();
        s.start(2, V, V, V).unwrap();
        let a = start(&s, &d).unwrap();
        assert!(a.arguments.contains(&s.identity().etl_basename));
        assert!(!a.arguments.contains(&"<owned-etl>".to_string()));
        assert!(a
            .arguments
            .windows(2)
            .any(|w| w[0] == "--log-mode" && w[1] == "circular"));
        s.started(3, V, V).unwrap();
        assert!(stop(&s, &d).is_err());
        s.stop_requested(4);
        s.stop(5, V, V).unwrap();
        assert_eq!(stop(&s, &d).unwrap().arguments, vec!["stop".to_string()]);
        s.stopped(6, V, V).unwrap();
        s.remove_filter(7, V, V).unwrap();
        assert_eq!(remove_filter(&s, &d), Err(Refusal::UnverifiedFilterRemoval));
        assert!(convert(&s, &d).is_err());
        // Synthetic verified cleanup only; no native command executed.
        s.removed(8, V, V).unwrap();
        assert!(convert(&s, &d)
            .unwrap()
            .arguments
            .contains(&"--component-id".into()));
    }
    #[test]
    fn cancelled_before_recording_cannot_convert() {
        let mut s = session();
        let d = dir(&s);
        s.stop_requested(1);
        assert_eq!(convert(&s, &d), Err(Refusal::WrongPhase));
    }
    #[test]
    fn recovery_never_yields_global_commands() {
        let mut s = session();
        let d = dir(&s);
        s.arm(0, baseline()).unwrap();
        s.uncertain();
        assert!(add_filter(&s, &d).is_err());
        assert!(start(&s, &d).is_err());
        assert!(stop(&s, &d).is_err());
        assert!(remove_filter(&s, &d).is_err());
        assert!(convert(&s, &d).is_err());
    }
}
