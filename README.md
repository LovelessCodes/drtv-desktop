# DRTV desktop

[![CI](https://github.com/LovelessCodes/drtv-desktop/actions/workflows/ci.yml/badge.svg)](https://github.com/LovelessCodes/drtv-desktop/actions/workflows/ci.yml)

A native desktop client for DRTV — DR's streaming service — for macOS, Linux and Windows, written
in Rust with `egui` and `libmpv`.

It is a dense, keyboard-and-mouse window rather than a television interface: a six-column poster
grid on a 1440×900 window, a hero on each title, and a player that is just the video and a HUD that
gets out of the way.

**This is an unofficial client.** It is not made, endorsed or supported by DR, and it ships no DR
logos, artwork or trademarks of its own. Everything you watch comes from DR's own service under
DR's own terms; if you are not in Denmark, most of the catalogue will not be available to you,
because that is DR's decision, not this app's.

## Installing

From [the latest release][release], for the Mac, Linux or Windows. libmpv travels with the app in
every case, together with everything libmpv links against that the operating system does not own.

**macOS** — unzip and move `DRTV.app` wherever you keep applications. It is ad-hoc signed rather
than notarised (there is no Apple developer account behind this), so the first launch needs
**System Settings → Privacy & Security → Open Anyway**, or:

```sh
xattr -dr com.apple.quarantine /Applications/DRTV.app
```

**Linux** — unpack the tarball anywhere and run `./drtv-desktop` from inside it. The binary finds its
libraries through an `$ORIGIN/lib` rpath, so the directory can live in `~/.local/opt`, on a USB
stick, or wherever. `RUNNING.txt` inside has the two symlinks that put it on your `PATH` and in your
application menu.

libmpv and its whole closure travel with it. What does not travel is the machine's own — the C
library and its loader, the OpenGL/Vulkan drivers, and the display server's client libraries —
because a copy of them could not work. Every desktop distribution has all of them, `HOST-LIBS.txt`
names them one by one next to the libraries, and it is there for the afternoon when one is missing.
The build is made against Ubuntu 24.04's glibc, so that is the floor.

**Windows** — unzip and run `drtv-desktop.exe`. Keep `libmpv-2.dll` beside it; Windows looks for it
next to the executable.

[release]: https://github.com/LovelessCodes/drtv-desktop/releases/latest

## What it does

- The DRTV front page as dr.dk/drtv composes it — its thirty-nine rows, its band, its order — with row
  contents fetched from the service that names them. The television edition is the fallback, not the
  default.
- Search across DR's catalogue, grouped the way DR groups it.
- Title pages: hero, description, seasons, episodes, resume points.
- Playback, including the titles DR labels `PlayReady`. Those are the licensed films and series —
  and over the HLS this client asks for, DR serves them as `METHOD=AES-128` with the key handed out
  over the same CDN session as the manifest, so libmpv decrypts them with nothing extra. What is
  deliberately missing is a CDM, and nothing here pretends to have one: if DR ever moves those
  renditions behind a licence server, the titles refuse and the app says so.
- Device-code sign-in, so the app can read your watch history, your list, and write your progress
  back. Signing in is optional; browsing and playing without it works. One row is the exception:
  *Mest sete lige nu* is computed per profile and DR refuses it without a token, so it appears once
  you are signed in.

[`docs/dr-client.md`](docs/dr-client.md) records how DR's own television client asks for all of
this — the endpoint templates, the parameter sets, and the one personal row that is not a list —
because every such question is cheaper to answer there than by guessing.

## What it does not do

- **Live television.** The TV endpoints this client speaks do not expose DR's live channels; the
  "Se live tv" rows in DR's front page are help links. Live is out of scope for now rather than
  half-built.
- **Any title that needs a CDM.** Nothing here bundles or talks to PlayReady, Widevine or FairPlay,
  and there is no plan to. DR's HLS renditions happen to be reachable without one; a rendition that
  is not will fail visibly rather than silently.
- **Downloads and casting.**

## Building

Instead of a download: you need Rust 1.95 or newer and a system libmpv.

```sh
# macOS
brew install mpv

# Debian/Ubuntu
sudo apt install libmpv-dev

# Fedora
sudo dnf install mpv-libs-devel

# Windows: put libmpv-2.dll on the build's library path, or set DRTV_MPV_LIB_DIR
```

```sh
cargo run --release -p drtv-desktop
```

The build script looks for libmpv in this order: `DRTV_MPV_LIB_DIR`, `vendor/mpv/<target>/lib`,
`pkg-config --libs-only-L mpv`, then the platform's usual places (including `brew --prefix mpv`). If
it cannot find one it warns and the binary will fail to start.

`RUST_LOG` works as usual (`RUST_LOG=drtv_app=debug`).

## Packaging

```sh
cargo xtask bundle   # → target/DRTV.app
cargo xtask icon     # → assets/icon/ (PNG sizes, plus AppIcon.icns on macOS)
```

Release builds are made by tagging: `.github/workflows/release.yml` bundles both Mac architectures
and publishes them, and a run can be repeated from the Actions tab for any existing tag.

`bundle` builds in release and assembles whatever the platform ships: on macOS a `DRTV.app` with
libmpv **and its entire dylib closure** in `Contents/Frameworks` (Homebrew's libmpv alone links
against sixty-odd libraries), every install name rewritten to `@rpath/…` and the bundle re-signed
inside out; on Linux `target/drtv-desktop-linux/`, the binary plus libmpv's closure in `lib/`, joined
by an `$ORIGIN` rpath; on Windows `target/drtv-desktop-windows/`, the exe with `libmpv-2.dll` beside
it.

The libraries the operating system owns are deliberately left out on every platform: glibc and the
loader, the graphics drivers, and the display server's client libraries on Linux — a bundled one of
those cannot work on a machine that is not the build machine. The Linux bundler asks every object it
ships what it declares in `DT_NEEDED` and refuses to finish if an answer is in neither `lib/` nor the
host.

## Where it remembers you

Signing in is optional: browsing, search and playback all work anonymously. DR keeps a watch
position per *profile*, though, which means an anonymous viewer gets no resume at all. So the app
keeps its own: `progress.json` in the data directory, written while a title plays and read when it
opens, and a title watched to the end is forgotten rather than offered its last two minutes again.
The later of the two positions wins, so signing in tomorrow does not undo tonight.

## Keys

| Key | Does |
| --- | --- |
| `/` or `⌘K` | Search, from anywhere |
| `Esc` | Back — leaves the player as well |
| `Space` | Play/pause |
| `←` `→` | Ten seconds back, ten seconds forward |
| `F` | Fullscreen |
| `S` | Subtitle tracks |
| `A` | Audio tracks |
| `M` | Mute |

## Layout

| Crate | What lives there |
| --- | --- |
| `drtv-net` | Blocking HTTP over `ureq`: one agent, one response type, no query strings in logs. |
| `drtv-api` | DR's wire format and the mapping to what a screen needs: cards, shelves, detail pages, markers, auth, session. |
| `drtv-player` | `libmpv` behind a render API, drawn into an offscreen framebuffer for egui to paint. |
| `drtv-ui` | Palette, fonts, primitives-drawn icons, and the widgets tiles and shelves are made of. |
| `drtv-app` | The shell: routing, worker threads, image cache, and the five screens. |
| `drtv-desktop` | The binary: window setup, nothing else. |
| `xtask` | The icon and the bundle. |

The UI thread never blocks: every network read and every image decode happens on a worker and comes
back as a message tagged with the generation of the page that asked for it, so a slow answer for a
page you have already left is dropped rather than drawn.

## Smoke tests

`DRTV_START` opens a route at launch, which is how the screens get checked without a mouse:

```sh
DRTV_START=detail:623436 cargo run -p drtv-desktop   # a title, by DR item id
DRTV_START=play:622108   cargo run -p drtv-desktop   # straight into the player
DRTV_START=search:borgen cargo run -p drtv-desktop
DRTV_START=account       cargo run -p drtv-desktop
DRTV_SCROLL=850          cargo run -p drtv-desktop   # start the front page that far down
```

`DRTV_SCROLL` exists for one reason: macOS delivers wheel events to the key window only, so a capture
made without bringing the app forward cannot scroll for itself. The offset applies to the first frame
of the front page and is then forgotten, so it never fights the viewer's own scrolling.

`cargo run -p drtv-api --example probe` prints the front page the way the app would draw it, which
is the quickest way to tell a wire-format change from a UI bug. `--television` prints the other
edition, which is what the app falls back to.

## The API

`docs/api/openapi.yaml` is the service this app reads, written out as an OpenAPI schema — every route
with the parameters that actually matter, and the payload shapes as they arrive. It is unofficial:
DR publishes no schema, so this one was taken off the wire.

```sh
python3 -m http.server -d docs/api 8080        # and open http://localhost:8080/
npx @scalar/cli document serve docs/api/openapi.yaml
```

`docs/dr-client.md` is the prose behind it: how the two front pages were measured, what DR's own
clients send, and which of it surprised us.

## Licence

GPL-3.0-or-later. The bundled Inter typeface is under the SIL Open Font License; its licence travels
with the font and with the app bundle.
