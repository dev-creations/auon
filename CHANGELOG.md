# Changelog

## [2.0.0](https://github.com/dev-creations/yanluo.io/compare/v1.3.0...v2.0.0) (2026-12-23)


### ⚠ BREAKING CHANGES

* rename project, crates, CLI and config from auon to yanluo

### Features

* **verification:** add failure traces, strict locators, API mocking, typed fields, and lifecycle hooks ([8651851](https://github.com/dev-creations/yanluo.io/commit/8651851ccc74828eed3527a807981972551358d0))
* **workbench:** distinguish Auto Smoke vs Spec-Verified depth, traces, and hooks ([35119b8](https://github.com/dev-creations/yanluo.io/commit/35119b8dbf928299afe036cefc1594afdcf4db7a))


### Bug Fixes

* **analyzer:** fix UTF-8 slicing safety, parser accuracy, and clippy warnings ([52d5bb7](https://github.com/dev-creations/yanluo.io/commit/52d5bb77ba65a4d6c815c13791808874e33ca001))
* **drivers:** isolate story auth contexts, fix dynamic routes, and harden auth plugins ([98a88e7](https://github.com/dev-creations/yanluo.io/commit/98a88e7bfb2ea5f7af0dcc89c77aa0360a26fde7))
* **engine:** prevent workbench state clobbering, manifest races, and HTTP edge cases ([6d3ba07](https://github.com/dev-creations/yanluo.io/commit/6d3ba07abca44d0ebab4d1e9aef4c7e37a284c52))
* **workbench:** make alerts persistent and eliminate destructive re-renders ([5376c95](https://github.com/dev-creations/yanluo.io/commit/5376c95b14f68acb3aa5e604504ab75b7a5626f0))


### Code Refactoring

* **auth:** remove legacy better-auth plugin alias ([9e510bb](https://github.com/dev-creations/yanluo.io/commit/9e510bb7c59671149ab36b8cdea3323384b8e10f))
* **auth:** rename generic email/password auth plugin to cookie-login ([7699b53](https://github.com/dev-creations/yanluo.io/commit/7699b5349bf6d717d718680eb15ceaedb4a1cf94))
* rename project, crates, CLI and config from auon to yanluo ([39110cd](https://github.com/dev-creations/yanluo.io/commit/39110cded796ab0f15e9128f6fb847014ee4edcb))

## [1.3.0](https://github.com/dev-creations/auon/compare/v1.2.0...v1.3.0) (2026-12-21)


### Features

* **config:** add exclude_routes and per-account route scoping across engines ([ab57a39](https://github.com/dev-creations/auon/commit/ab57a399701b1c15afa9253b78fd2c6a033926a1))


### Bug Fixes

* **drivers:** add IPv4/IPv6 localhost fallback in HTTP driver and warn on empty_list HTTP 404 ([8ce7b12](https://github.com/dev-creations/auon/commit/8ce7b12d727a3211fbf54956d7b7dff26ff72691))
* **ir:** prefer static sibling routes over dynamic params in find_api_route ([55f0c39](https://github.com/dev-creations/auon/commit/55f0c39bd7a4e669d2a11c418d001203c233e10b))
* **sandbox:** auto-resolve mount GET fetches, wire intercept gate and discover SPA CSS ([539a4c8](https://github.com/dev-creations/auon/commit/539a4c863eedbba09d7480cc9f8acd3b61806572))

## [1.2.0](https://github.com/dev-creations/auon/compare/v1.1.1...v1.2.0) (2026-12-21)


### Features

* **analyzer:** add universal native comment & in-function story extractor ([776f04b](https://github.com/dev-creations/auon/commit/776f04b038c6e6e92f415d3bca56225d61d99238))
* **runtimes:** add Rust & Node.js plugins and wire native comments across all 6 languages ([77464bf](https://github.com/dev-creations/auon/commit/77464bf04ff5729258c31b0fcdde05a2fd7439a3))


### Bug Fixes

* **engine:** honor --base-url override in browser engine and skip AUON012 when statuses are uninferred ([6ba96bd](https://github.com/dev-creations/auon/commit/6ba96bdb79d220750cc27a5a8a5d34c8d0dccd97))
* **workbench:** reflect manual story/page runs and canonical browser_report.results in Overview ([4f2d89b](https://github.com/dev-creations/auon/commit/4f2d89b2664f768f68867ed818a69e1524d290a5))
* **workbench:** skip esbuild UI sandbox bundling for non-JS runtimes and non-JS routes ([f4026cd](https://github.com/dev-creations/auon/commit/f4026cdb4866157a8f719dc46abdeb02f55324d3))
* **workbench:** style select dropdowns with proper chevron spacing ([0742e09](https://github.com/dev-creations/auon/commit/0742e09b12fbaa8b330a7c77d4c8670c00f4d62e))


### Documentation

* add platform, API test, browser E2E, stories, and contract verification guides ([be13ad7](https://github.com/dev-creations/auon/commit/be13ad7f78a53f92a9b0677ca41a6674f665c1b6))

## [1.1.1](https://github.com/dev-creations/auon/compare/v1.1.0...v1.1.1) (2026-12-20)


### Bug Fixes

* **security:** harden Workbench server, storage config, and UI sandbox ([9fbce53](https://github.com/dev-creations/auon/commit/9fbce53391b7a07408880667ba128621d1671e20))
* **security:** pass driver secrets via stdin and harden HTTP, browser, and parsers ([8b63121](https://github.com/dev-creations/auon/commit/8b6312149545eb691e29ae7f0089a85b6c37b198))

## [1.1.0](https://github.com/dev-creations/auon/compare/v1.0.0...v1.1.0) (2026-12-20)


### Features

* **analyzer:** add Go HTTP and Elixir Phoenix runtime plugins ([5e9184d](https://github.com/dev-creations/auon/commit/5e9184d2f682a04757709fbba2d7b66a7d6fcb23))
* **workbench:** redesign UI with clean light layout and progressive disclosure ([016a056](https://github.com/dev-creations/auon/commit/016a0567a65402cc37a41105c788e11aecbabac9))


### Bug Fixes

* **api:** force live_http transport for non-JS runtimes and pass API mode from UI ([32bd6c1](https://github.com/dev-creations/auon/commit/32bd6c191f2ec4006a01869e2e3d2e8ce9767727))
* **api:** read manifest.api_routes in single-call live_http detection ([14898be](https://github.com/dev-creations/auon/commit/14898be055d73a18500fe832e575787ab7b438a8))

## 1.0.0 (2026-12-17)


### Features

* **analyzer:** add OXC contract parser and modular runtime plugins ([48c5cb7](https://github.com/dev-creations/auon/commit/48c5cb714d0eef588b594e68cd503cb1bb196427))
* **browser:** add modular Playwright driver for Chromium, Firefox and WebKit ([f1af756](https://github.com/dev-creations/auon/commit/f1af75625a5b25c3a692f385dfdd3c90fe3bac6a))
* **core:** add Auon IR, formal model checker and driver protocol crates ([a07976e](https://github.com/dev-creations/auon/commit/a07976e6f2956ac727c0faf17138572019516d27))
* **engine:** add modular engine registry, SQLite history, AI logs, CI reports and CLI ([52016ce](https://github.com/dev-creations/auon/commit/52016ce0d79f6be1d1fc448a20474f7df44f96c6))
* **workbench:** add deterministic code-UI driver, auth plugins and TypeScript-checked UI ([dbffad1](https://github.com/dev-creations/auon/commit/dbffad14596863e92a6edfc6e7a7b11910dd0008))


### Code Refactoring

* **core:** translate Rust crates to English and remove legacy ve identifiers ([138a6ee](https://github.com/dev-creations/auon/commit/138a6ee3ab94b3cd0a3317672b95961323a3a4c8))
* **runtimes:** translate Workbench UI, drivers and playgrounds to English and rename ve identifiers ([d0c34d8](https://github.com/dev-creations/auon/commit/d0c34d8e9ae8b78ff531e9611d7d4f4e22ee1b19))


### Documentation

* add README, architecture guides, agent skill and playground examples ([6517af9](https://github.com/dev-creations/auon/commit/6517af90b2dc1f69248a75bc8114a16ebe9838af))
* rewrite README and translate docs and agent skill to English ([73bb248](https://github.com/dev-creations/auon/commit/73bb248061c95721d387d6aea7392ab1da3c3d06))
