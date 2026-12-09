# platynui-native

`platynui-native` exposes the PlatynUI runtime to Python. It is mainly used by the Robot Framework libraries of PlatynUI, but it is also useful for smoke tests, experiments, and custom Python wrappers.

Most users should start with the root [README](https://github.com/imbus/robotframework-PlatynUI#readme), the CLI, or `PlatynUI.BareMetal`. Use this package directly when you need Python access to runtime queries, nodes, pointer/keyboard actions, screenshots, or highlights.

## Install

`robotframework-PlatynUI` installs this package as a dependency. To use it on its own:

```sh
uv pip install --pre platynui-native
# or
pip install --pre platynui-native
```

## A first query

```python
from platynui_native import Runtime

runtime = Runtime()
for window in runtime.evaluate("//control:Window"):
    print(window.name)
```

## Notes

- Platform operations such as pointer, keyboard, screenshots, and highlights depend on the platform and session; see the platform support table in the root README.
- The public Robot Framework API lives above this package; this package is the lower-level bridge.
- `Runtime.new_with_mock()` needs a build with the `mock-provider` feature, which the published packages do not include; the contributing guide shows how to build it.

## More information

- [PlatynUI README](https://github.com/imbus/robotframework-PlatynUI#readme) - project overview.
- [Contributing guide](https://github.com/imbus/robotframework-PlatynUI/blob/main/CONTRIBUTING.md) - building from source, the mock build, and contributing.

## License

Apache-2.0. See the repository's LICENSE file.
