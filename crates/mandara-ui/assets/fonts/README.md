# Bundled fonts

These faces are embedded in `mandara-ui` and registered with the text system by
`mandara_ui::fonts::register_bundled_fonts`, so a family named in the config
resolves on every machine.

| File                             | Family                                                                     | License                                                    | Upstream                                                                       |
| -------------------------------- | -------------------------------------------------------------------------- | ---------------------------------------------------------- | ------------------------------------------------------------------------------ |
| `google-sans-flex.ttf`           | Google Sans Flex (variable: weight, width, optical size, slant, roundness) | SIL Open Font License 1.1 (`OFL-GoogleSansFlex.txt`)        | <https://github.com/googlefonts/googlesans-flex>                                 |
| `unbounded.ttf`                  | Unbounded (variable: weight)                                               | SIL Open Font License 1.1 (`OFL-Unbounded.txt`)            | <https://github.com/google/fonts/tree/main/ofl/unbounded>                       |
| `material-symbols-rounded.ttf`    | Material Symbols Rounded (variable: fill, grade, optical size, weight)     | Apache License 2.0 (`material-symbols-LICENSE.txt`)        | <https://github.com/google/material-design-icons> (its `variablefont/` tree)    |

Google Sans Flex is the interface and display face by default, in the shell
and in Studio; Unbounded sets Studio's display moments (page titles, the Home
greeting); Material Symbols Rounded draws the icons of the gpui-m3 components
(`mandara_ui::m3`). The software painters (lock screen, desktop backdrop)
register the text faces in their own font database too, so the defaults
resolve there.
