# Lector Workspace

This workspace contains two separate projects:

- `lector/` - the Rust diagnostic runner.
- `target-java-app/` - a deliberately failing Maven project for JVM diagnostic tests.

The first target workflow is:

```powershell
cd lector
cargo run -- run --cwd ..\target-java-app -- mvn test
```

Java and Maven must be installed for the target app command to run. The Rust analyzer has unit tests that exercise JVM stack parsing without requiring Maven.
