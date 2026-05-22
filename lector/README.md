# Lector

Lector runs developer commands and returns compact deterministic diagnostics for AI agents.

The first slice is intentionally narrow:

- one executable, `lector`
- one public command, `lector run -- <command>`
- automatic analyzer selection
- first internal analyzer: `jvm`
- compact JSON output with likely root cause, internal/external scope, evidence, filtered counts, and follow-up handles

## Example

```powershell
lector run --cwd ..\target-java-app -- mvn test
```

Captured output can also be piped into Lector:

```powershell
mvn test 2>&1 | lector
```

The command is executed normally. Lector captures stdout/stderr, chooses the JVM analyzer for Maven/Gradle/Java commands, parses stack frames, filters common framework frames, and emits a bounded JSON report.

## Beacon Stream

Use `--json-stream` when an agent or CI system wants live typed events while the command is still running:

```powershell
lector run --json-stream -- mvn test
mvn test 2>&1 | lector --json-stream
```

The stream is newline-delimited JSON. Beacon events come first, followed by one final report:

```json
{"kind":"beacon","type":"process.started","severity":"info",...}
{"kind":"beacon","type":"failure.first_seen","severity":"error",...}
{"kind":"final","report":{...}}
```

## Reality Check

This is feasible if the first version stays disciplined. The valuable product is not a generic regex wrapper; it is a runner plus domain analyzers that return small, stable, re-queryable artifacts.

The MVP should prove these claims before adding MCP, SQLite history, or more domains:

1. It finds likely root frames in JVM failures more reliably than reading raw Maven output.
2. It reduces agent turns by making the next edit obvious.
3. It names what it filtered and preserves a handle for drill-down.

## Near-Term Roadmap

1. JVM parser: Surefire/JUnit assertion failures, NPE, BeanCreationException.
2. Session storage: persist raw output and report by `run_id`.
3. Query command: `lector query <run_id> full_stack`.
4. MCP server mode.
5. Additional analyzers: CMake, pytest, node, container, cargo.
