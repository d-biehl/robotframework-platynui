# platynui-provider-java

Delivery package for PlatynUI's **in-JVM Java agent** — the artifact PlatynUI loads into a target
JVM to read Swing/AWT applications from the inside, past what the Java Access Bridge exposes. The
agent serves Swing/AWT on Windows today; Swing/AWT and JavaFX on Linux are planned.

It carries exactly one thing: `platynui-agent.jar`. No automation logic, no dependencies.

## Installing it is the consent

Java agent support is opt-in **by installation**. Without this package PlatynUI reports Java agent
support as unavailable and instruments nothing; uninstalling removes the capability. That is why it
is a separate package rather than a flag — an environment either has the artifact or it does not,
and that decision is visible in its own dependency list.

```sh
pip install --pre "robotframework-PlatynUI[java]"     # for a test run
pip install --pre "platynui-inspector[java]"          # for the Inspector
```

The `[java]` extras, and `robotframework-PlatynUI[all]`, pin this package to the exact matching
version. That is not pedantry: an agent cannot be unloaded from a JVM, so a version mismatch has
exactly one remedy — restart the application — and the connection is refused rather than degraded.

The JAR is platform- and Python-version-neutral, so this ships as a `py3-none-any` wheel. It is not
duplicated into the per-platform native wheels, and building those needs no JDK.

## Finding the JAR

PlatynUI finds it by itself, through the `platynui.providers` entry point this package registers,
which it reads with the Python interpreter of an environment: the Inspector and the CLI ask the
environment they are installed in, and a test run asks the active virtual environment
(`VIRTUAL_ENV`, which an activated environment and `uv run` set). Install the package into the same
environment as the library or tool that uses it.

The command line exists for the one case PlatynUI cannot help with: a target JVM where dynamic
attach is blocked, so the agent has to go on the launch command line by hand.

```sh
platynui-provider-java agent-path        # → …/platynui_provider_java/agent/platynui-agent.jar
platynui-provider-java info              # → {"agent_jar": "…", "version": "…"}

java -javaagent:$(platynui-provider-java agent-path) -jar theirapp.jar
```

## More information

- [PlatynUI README](https://github.com/imbus/robotframework-PlatynUI#readme) - project overview and Java support.
- [Contributing guide](https://github.com/imbus/robotframework-PlatynUI/blob/main/CONTRIBUTING.md) - building the agent and this package from source.

## License

Apache-2.0. See the repository's LICENSE file.
