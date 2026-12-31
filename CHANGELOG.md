# Changelog

## [0.1.5](https://github.com/arkwarden-io/arkwarden-hcl-parser/compare/v0.1.4...v0.1.5) (2026-12-31)


### Build & Dependencies

* **deps:** bump golang.org/x/text from 0.31.0 to 0.39.0 in /oracle ([#24](https://github.com/arkwarden-io/arkwarden-hcl-parser/issues/24)) ([f9debc9](https://github.com/arkwarden-io/arkwarden-hcl-parser/commit/f9debc9398f30340b717ce346b15c98169604caadefdf24295763fd475f8ea9f))
* **deps:** bump hcl-edit from 0.10.1 to 0.10.4 ([#26](https://github.com/arkwarden-io/arkwarden-hcl-parser/issues/26)) ([d89225a](https://github.com/arkwarden-io/arkwarden-hcl-parser/commit/d89225af422c61d290f2df2f2213d7ae79d183030c76bcd97bf90aecfaaf5f71))

## [0.1.4](https://github.com/arkwarden-io/arkwarden-hcl-parser/compare/v0.1.3...v0.1.4) (2026-12-30)


### Bug Fixes

* refuse sources that would stall the parser and decode escapes in template directives ([#22](https://github.com/arkwarden-io/arkwarden-hcl-parser/issues/22)) ([cd053f4](https://github.com/arkwarden-io/arkwarden-hcl-parser/commit/cd053f4101fd07223889440c1f32edc59d63cc8fdedc6eff7790c0ca0bc2158c))

## [0.1.3](https://github.com/arkwarden-io/arkwarden-hcl-parser/compare/v0.1.2...v0.1.3) (2026-12-28)


### Features

* add a browser build and parseExpression, and accept repeated object keys ([#16](https://github.com/arkwarden-io/arkwarden-hcl-parser/issues/16)) ([2c8fe38](https://github.com/arkwarden-io/arkwarden-hcl-parser/commit/2c8fe38032d84efb90b82287296ddd38e322698ad8f8f54a3533372d5b5b2ec3))


### Bug Fixes

* **parse:** accept a multi-line for expression in a file where an object repeats a key ([#19](https://github.com/arkwarden-io/arkwarden-hcl-parser/issues/19)) ([83669a6](https://github.com/arkwarden-io/arkwarden-hcl-parser/commit/83669a6e29b472ec0e715e51f06fb903142e58c236d40a6f5259e56dbd28f7b2))
* reject for expressions whose in or if runs into the next word ([#18](https://github.com/arkwarden-io/arkwarden-hcl-parser/issues/18)) ([81b43a5](https://github.com/arkwarden-io/arkwarden-hcl-parser/commit/81b43a5fe08cc7146e5eade1028ca6728776b8424631a10dca53252b7da7d443))


### Documentation

* **security:** add safe harbour for good-faith research ([#15](https://github.com/arkwarden-io/arkwarden-hcl-parser/issues/15)) ([a6b0fb7](https://github.com/arkwarden-io/arkwarden-hcl-parser/commit/a6b0fb7f4ce9ac601d663463d1b83debfd76a5d94062873704e5e741c1b02d42))
* show the black and white logo in the README ([#20](https://github.com/arkwarden-io/arkwarden-hcl-parser/issues/20)) ([fd4793c](https://github.com/arkwarden-io/arkwarden-hcl-parser/commit/fd4793c95bc069e24ee6a2118d0a56164ca3b15e27d50c778ce609a698e18883))


### Build & Dependencies

* **deps:** bump github.com/hashicorp/hcl/v2 from 2.25.0 to 2.26.0 in /oracle in the oracle group ([#12](https://github.com/arkwarden-io/arkwarden-hcl-parser/issues/12)) ([3c7db38](https://github.com/arkwarden-io/arkwarden-hcl-parser/commit/3c7db380e4f46cd2d1b45a894ebf8f2332748fe6b95eda97dd296a6b58eaa2db))

## [0.1.2](https://github.com/arkwarden-io/arkwarden-hcl-parser/compare/v0.1.1...v0.1.2) (2026-12-16)


### Bug Fixes

* read HCL the way Terraform does, refuse oversized sources and check every position against Terraform ([#10](https://github.com/arkwarden-io/arkwarden-hcl-parser/issues/10)) ([9e9adce](https://github.com/arkwarden-io/arkwarden-hcl-parser/commit/9e9adcedee3441f57ad087ef53fd628abb5dbc76629116b2d6c3e20a8ad71887))

## [0.1.1](https://github.com/arkwarden-io/arkwarden-hcl-parser/compare/v0.1.0...v0.1.1) (2026-12-15)


### Documentation

* rewrite the README around what the parser does and how to install it ([#6](https://github.com/arkwarden-io/arkwarden-hcl-parser/issues/6)) ([3030925](https://github.com/arkwarden-io/arkwarden-hcl-parser/commit/30309255f9910fc3f914ee0027bac9533d5e4e5751b69b8c9bd05406f12c8ffb))

## 0.1.0 (2026-12-15)


### Features

* parse HCL into blocks and attributes with exact source positions, for Rust and as a WASM npm package ([#1](https://github.com/arkwarden-io/arkwarden-hcl/issues/1)) ([b70caad](https://github.com/arkwarden-io/arkwarden-hcl/commit/b70caadb254c03289f2a8bfb215e501e41b97479d83c27b325ecd4c0cc7c1cb2))


### Bug Fixes

* **parse:** accept a byte order mark and return errors instead of panicking ([#3](https://github.com/arkwarden-io/arkwarden-hcl/issues/3)) ([3c13e73](https://github.com/arkwarden-io/arkwarden-hcl/commit/3c13e734e93928d286c06f0fe18f580942010aaee5b178656c97b2722f26febd))


### Build & Dependencies

* rename to arkwarden-hcl-parser and publish it to npm through release-please ([#4](https://github.com/arkwarden-io/arkwarden-hcl/issues/4)) ([884bfbf](https://github.com/arkwarden-io/arkwarden-hcl/commit/884bfbf3760376613b8d95bb5fba9f4714bbaedb96cfda1a5fcc0adabeb2789c))
