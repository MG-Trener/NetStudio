# Licensing and dependency review

Product license and commercial distribution terms are not yet selected. Do not assume a license for the repository. Prefer MIT/Apache-2.0/BSD/ISC dependencies. Audit transitive dependencies, bundled assets and system runtime redistribution; document exceptions before release. No Npcap/WinPcap SDK, DLL or wrapper requiring them. SBOM, notices, vulnerability scans and name/trademark review remain pending.

CodeMirror 6 editor uses codemirror, @codemirror/state/view/language, SQL/JSON/XML/YAML language packages, legacy-modes and @lezer/highlight. Upstream packages are intended to be MIT-licensed; resolved transitive versions, notices, SBOM and vulnerability audit remain pending the authorized dependency install/build. Local bundled assets only; no external editor CDN.
