# Architecture

NetStudio is a local modular monolith, not a web service.

```
React/TypeScript -> Tauri typed IPC -> application services -> domain
                                         | -> SQLite storage
                                         | -> platform adapters
                                         | -> tool modules
```

E0 creates core (pure rules/errors), application (jobs/use cases), storage (SQLite), platform (capability reporting) and desktop (composition/IPC). Add tool-specific crates when useful. UI has eight module entry points; unfinished features must be labelled planned. No network calls on startup; no arbitrary shell bridge. Privileged helper, native capture and remote management are deferred to their specified stages.

The original specification keeps its existing filename. See decisions/0001-foundation.md for decisions and outstanding validation.
