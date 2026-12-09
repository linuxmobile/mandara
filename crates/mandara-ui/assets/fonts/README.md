# Bundled fonts

Both faces are embedded in `mandara-ui` and registered with the text system by
`mandara_ui::fonts::register_bundled_fonts`, so a family named in the config
resolves on every machine.

| File                   | Family                                                                     | License                                              | Upstream                                                  |
| ---------------------- | -------------------------------------------------------------------------- | ---------------------------------------------------- | --------------------------------------------------------- |
| `google-sans-flex.ttf` | Google Sans Flex (variable: weight, width, optical size, slant, roundness) | SIL Open Font License 1.1 (`OFL-GoogleSansFlex.txt`) | <https://github.com/googlefonts/googlesans-flex>          |
| `unbounded.ttf`        | Unbounded (variable: weight)                                               | SIL Open Font License 1.1 (`OFL-Unbounded.txt`)      | <https://github.com/google/fonts/tree/main/ofl/unbounded> |

Google Sans Flex is Studio's interface face by default; Unbounded sets
Studio's display moments (page titles, the Home greeting).
