<h1 align="center"><img src="docs/logo.svg" alt="screenwords" width="360"></h1>

<p align="center"><strong>Words, on screen, in motion.</strong></p>

<p align="center">
A from-zero video-story engine in pure Rust: a lossless document model, an atomic
edit engine, an MCP-native tool surface, a web editor, an animated HTML renderer
and a deterministic MP4 pipeline — in <strong>one binary</strong>.
</p>

<p align="center">
<a href="https://www.rust-lang.org/">Rust</a> · v1.0.0 · MIT License
</p>

---

**screenwords** turns a written story into an animated video. You author a
transcript; every word carries a rational-precision time anchor. Titles,
captions, kinetic words, charts and backgrounds ride the timeline *on those word
anchors*, so an edit to the script re-flows the film. The same component library
draws the editor stage, the exported player and every MP4 frame — there is one
renderer, not three.

![The screenwords editor](docs/screenshots/editor.png)
*The web editor: the story's scenes, the live stage, and the word-anchored multi-track timeline.*

<p align="center">
  <img src="docs/screenshots/map.png" width="19%" alt="A world map: Greenland carried to the equator at its true size">
  <img src="docs/screenshots/scene3d.png" width="19%" alt="A 3D scene with a phone">
  <img src="docs/screenshots/film-look.png" width="19%" alt="An illustrated scene under the golden film look">
  <img src="docs/screenshots/html-scene.png" width="19%" alt="An HTML scene: a list that fills in word by word">
  <img src="docs/screenshots/kinetic-words.png" width="19%" alt="Kinetic words">
</p>
<p align="center"><em>Five frames as the renderer draws them — a map, a 3D scene, a film look, an HTML scene, kinetic words.</em></p>

## Why this exists

The Screenwords macOS app is a word-anchored video editor. This repository is a
from-scratch Rust re-implementation of its engine contracts — built std-only
wherever possible: JSON, a regex subset, DEFLATE, ZIP and HTTP/1.1 (both ways)
are implemented inside the crate. The only external dependencies are ONNX
Runtime for on-device text-to-speech and rustls for HTTPS photo search.

What you get from one `cargo build`:

- **A document model** — rational time, tracks / clips / components / audio
  events, transcripts with per-word anchors; unknown fields survive load/save
  (lossless round-trips).
- **An edit engine** — atomic batches, `ref` chaining, `ifRevision` conflict
  errors, ripple cuts, transcript correction, undo/redo with labels.
- **613 built-in components** — titles, captions, shapes, charts, backgrounds,
  transitions ([full catalog](COMPONENTS.md)), all drawn by one shared library
  injected into both the editor and the player.
- **A film look** — `set_theme {look}` lays a finishing pass over every
  frame on the GPU: print tone, grade, bloom and halation, lens, grain, gate
  weave, texture, drawings per second, a 180° shutter and a matte, from ten
  presets (`film`, `golden`, `monochrome`, `silent`, `storybook`, `paper`,
  `ink`, `vhs`, `glossy`, `scope`) or key by key
  ([details](COMPONENTS.md#film-look)). Type stays exact on top.
- **A web editor** (`screenwords app`) — a story is written here: the
  **Cast** (characters, drawn live as the scenes will draw them), the
  **Script** (every line with who says it, each speaker's voice, one button to
  voice it) and the **Story** (scenes: place, people, what they do on which
  line). Then timeline, transcript, find, chapters, subtitles, dry-run cut,
  HTML export and MP4 render — every change one undoable edit, autosaved into
  the project bundle. An agent writes through the same edits over MCP.
- **An MCP server + stdio proxy** — point any MCP-speaking agent at your editor
  and let it read the transcript, place components, cut the film.
- **On-device TTS** — English and Turkish voices via ONNX models fetched on
  first use; nothing leaves the machine.
- **A deterministic MP4 pipeline** — frames are *drawn* at `t = i / fps` over
  CDP (not captured from playback) and encoded by Chrome itself (H.264, else
  VP9); the sound is levelled here (EBU R 128 loudness, true-peak limiter),
  encoded (AAC, else Opus), measured again after encoding, and the binary
  writes the MP4. No Node, no ffmpeg: the binary and Chrome. HTML scenes
  and captions are painted into the frame inside the page, and the film is
  drawn in ten-second parts by up to three pages at once
  (`SW_RENDER_WORKERS`); the file is the same from one page or from three,
  and the same on every run.

## Quickstart

```bash
git clone https://github.com/halilugur/screenwords
cd screenwords
cargo build --release

# open the bundled demo story in the editor
./target/release/screenwords app examples/hello
# → UI:  http://127.0.0.1:7846/   (MCP on the same port, token printed)

# or start a brand-new vertical project
./target/release/screenwords app my-story --create
```

Type your narration into the Voice panel and press **Generate** — the
transcript is authored and spoken on-device in one step. Add components from
the catalog, then **Create video** for a self-contained animated HTML file or
**Render MP4** for the final cut.

### The 60-second CLI tour

```bash
sw=./target/release/screenwords

sw app examples/hello                  # editor + MCP server, one document
sw render examples/hello --out hi.html # self-contained animated player
sw srt examples/hello --format vtt     # subtitles from the edited transcript
sw chapters examples/hello             # chapters + YouTube description
sw validate some-package.swanim.zip    # lint a .swanim animation package
sw tts "Merhaba dünya" --lang tr --out merhaba.wav   # --rate 0.6-1.5, 1 = calm narration
sw check examples/hello                # one verdict before rendering: ok, or the problems
sw run examples/story/build.js --project examples/story --new --format=16:9   # a film built by a script
sw tools                               # the tool surface and its version, as JSON
```

MP4 export is the same binary: it drives headless Chrome itself, the way the
editor does (no Node, no helper scripts):

```bash
sw render examples/hello --out hi.mp4      # or: sw render hi.html --out hi.mp4
```

## The document and its tools

A project is a folder with a `project.json` (the film) and a `revision.json`
(the edit history head). Everything — UI, CLI, MCP tools, renderer — reads and
writes that one document through the edit engine:

```
            ┌────────────┐   MCP (Streamable-HTTP)
   agent ───┤ stdio proxy ├──────────┐
            └────────────┘           ▼
   browser ─────────────────► screenwords app
                                   │  atomic edits, undo, autosave
                                   ▼
                            project.json ◄── screenwords CLI (validate, cut,
                                   │          anchor, srt, chapters, render)
                                   ▼
                     player.html ──► screenwords render ──► film.mp4
```

### MCP surface

`screenwords mcp` is a drop-in stdio proxy for any MCP client:

```json
{ "mcpServers": { "screenwords": {
    "command": "/path/to/screenwords",
    "args": ["mcp"],
    "env": { "SCREENWORDS_MCP_TOKEN": "<token from the ready line>",
             "SCREENWORDS_MCP_PORT": "7846" } } } }
```

An editor left running across a rebuild keeps answering with the old program;
every tool result then carries `editorOutdated`, which says to restart it.

The token is new on every start. To register the client once, start the
editor with the same `SCREENWORDS_MCP_TOKEN` (16-128 characters of
`A-Z a-z 0-9 - _`) and it keeps that token across restarts.

Tools: `get_project`, `get_transcript`, `find_in_transcript`, `list_chapters`,
`list_notes`, `export_subtitles`, `get_history`, `list_components`,
`apply_edits`, `author_transcript`, `set_theme`, `synthesize_speech`,
`find_background`, `preview_frames`, `check_film`, `import_image`,
`import_audio`, `import_video`, `set_scenes`, `start_from_template`,
`render_video`, `undo`, `redo` (`sw tools` lists every tool and argument).
One-shot calls work without a client: `sw call list_components '{}'`.

**The surface is a contract.** `toolsVersion` (in `sw tools`, `sw --version`
and the MCP `initialize` answer) goes up only when a tool, an argument or an
edit is taken away or changes its meaning; a caller written for one number
works with every binary that says it, and `SCREENWORDS_TOOLS=N` makes the
binary refuse a caller written for another. The surface is recorded in
`tests/golden/tools.json`: `cargo test` fails on a change that is not
recorded, and on one that takes something away under the same number.

**One verdict before publishing.** `check_film` (`sw check <project>`) looks
at a moment of every second and measures the sound: what leaves the frame or
sits under a Short's controls, text over text, footage that freezes, words
with no voice or timed where the voice is silent, a level that would clip.
`problems` fail the film, `warnings` (a bare frame, a still stretch, music
loud under the voice) do not; a pipeline with no person in it renders and
publishes on `ok` alone.

**A film can be a script.** `sw run build.js --project DIR` runs JavaScript in
the binary's own Chrome: `await call(tool, arguments)` is any tool applied to
the bundle, `await words()` the words with their times once the voice is in.
The four narrated examples ([story](examples/story/build.js),
[tale](examples/tale/build.js), [podcast](examples/podcast/build.js),
[son-isik](examples/son-isik/build.js)) are built this way, voice and MP4
included, with nothing but the binary.

**Templates are data.** `start_from_template` lays a recurring format onto a
fresh project: beats in order, a chapter per beat, captions, music. The
built-in formats are in [`src/assets/templates.json`](src/assets/templates.json);
a channel adds or replaces its own with `*.json` files in the folder
`SCREENWORDS_TEMPLATES` names, a project with files in its bundle's
`templates/` folder.

An agent designs with the same loop a person would. `list_components
{componentId}` lists every param that component's renderer really reads
(generated from the renderers by `screenwords dev param-docs`), an edit warns
about a param the component ignores, `import_image` brings in a picture or a
screenshot of a web page, and `preview_frames` returns one contact sheet of
the film's moments together with what the pixels say: what runs off the
frame, what sits against an edge, what painted nothing.

A scene is drawn with canvas code (`codeOverlay_<slug>`) or written as HTML
and CSS (`htmlOverlay_<slug>`), whose animations are set to the film's time
frame by frame and whose elements appear on the words they are tied to. The
browser's own styles are removed once, for the pages and for every scene, so
nothing on screen comes from the browser. Sound is part of the document too:
`add_music` and `add_sound` place generated music and effects, mixed with the
narration into the film's one track and ducked wherever someone speaks.

A story built end-to-end through MCP looks like
[`examples/hello`](examples/hello) — one `author_transcript` call plus one
atomic `apply_edits` batch placed every component and chapter in it
(the kinetic words above are from it).

## Architecture

| Module | Role |
| --- | --- |
| `project` | Document model: rational time, tracks/clips/components, word anchors |
| `edits` | The edit engine: atomic batches, conflicts, ripple cuts, undo/redo |
| `swanim` | `.swanim` package validator: manifest rules, limits, blocked-API scan |
| `reads` | Transcript views & search, chapters, notes, SRT/WebVTT export |
| `mcp` / `mcp_proxy` | Streamable-HTTP MCP client and the stdio bridge |
| `server` / `ui` / `render` | MCP server, web editor, shared animated renderer |
| `theme` / `look` | The palette and the film look: document data the renderer finishes every frame with |
| `tts` | On-device ONNX voices (English Phonon, Turkish Ahenk Cep and Antalia-2 Mini) + alignment |
| `whisper` / `align` | Hearing a recording (Whisper, run here: log-mel, greedy decoding, word times from cross-attention) and laying what was heard onto the written words |
| `tinyasr` | Hearing a recording with tinyasr instead, through the separate program `tinyasr-hear` |
| `fetch` | The pinned Chrome and the speech models, fetched once by the binary |
| `script` | `screenwords run`: a film built by a JavaScript program calling the tools |
| `chrome` | Headless Chrome driven over its DevTools protocol: the WebSocket client, a page, the film's stage |
| `mp4` / `mux` / `media` | The render: frames and sound encoded in the page, the MP4 written here; audio and footage read through Chrome's codecs |
| `loudness` | EBU R 128 loudness, true peak, look-ahead limiter |
| `preview` / `check` | Looking at the film before rendering it: measured boxes, contact sheets, one verdict |
| `templates` | Recurring formats, as data |
| `devtools` | The repository's upkeep: `screenwords dev test-draw \| param-docs \| fonts \| golden \| tools` |
| `json`, `regex`, `http(d)`, `inflate`, `zip` | The std-only foundations |

Component renderers live in [`src/assets/components/`](src/assets/components) —
one ordered library injected into both pages at serving time; `cargo test`
fails if the editor and player ever drift apart.

## Requirements

- Rust (stable), any desktop OS Chrome runs on
- Nothing to install for MP4 export, previews, page screenshots and reading
  MP3/M4A/video files: on its first use the binary fetches one fixed build of
  Chrome for Testing (about 200 MB) into `~/.screenwords/chrome`
  (`SCREENWORDS_HOME` moves it), so every machine draws with the same Chrome
  and a browser update changes nothing. `CHROME_PATH` names another Chrome,
  `SCREENWORDS_CHROME=system` uses the system's own, `CHROME_FLAGS` adds
  flags such as `--no-sandbox` in a container. No Node, no ffmpeg
- Speech recognition for word timing (`align_transcript`, `check-voice`) is
  Whisper run in the binary: the model named is fetched once into
  `~/.screenwords/models` (small: about 970 MB). `screenwords setup --whisper
  small` fetches Chrome and a model ahead of time. Built with `--features cuda`,
  it runs on an NVIDIA card when `SCREENWORDS_WHISPER_GPU` is set, and on the
  processor when the card does not start.
  `--model tinyasr` hears
  with [tinyasr](https://github.com/dkaraush/tinyasr) instead: 35 MB, about a
  second for a minute of speech. It is GPL-3.0, so it is a program of its own,
  `tinyasr-hear`, found on the PATH or named in `SCREENWORDS_TINYASR`
- Voice models are fetched by the binary the first time a voice is asked
  for (English 70 MB, Turkish 35 MB, the 31-language set 400 MB, the English
  word aligner 95 MB), into `./tts-models` when that folder is there, else
  `~/.screenwords/models/tts`; `screenwords setup --tts tr` fetches one
  ahead of time. Antalia alone is staged by copying its folder

## Testing

```bash
cargo test    # engine contracts, renderer data, UI routes, pages, the render itself
```

With Chrome on the machine the tests also draw: the component library's own
checks run in it (`screenwords dev test-draw`), every catalog component and
the sample film are drawn and compared with the record in
[`tests/golden`](tests/golden) (`screenwords dev golden`; `--update` records a
change that is meant), a clip is rendered and read back, and a sound goes
through the encoder and comes back. Without Chrome those tests pass unrun,
unless `SW_REQUIRE_CHROME` is set, as it is on CI.

## License

[MIT](LICENSE) © Halil UGUR

The Turkish voice is Ahenk Cep, Ahenk (https://github.com/ozguradmin/ahenk-turkish-tts),
CC BY 4.0, from [ozgurguler/ahenk-cep-tr](https://huggingface.co/ozgurguler/ahenk-cep-tr)
(its `onnx/` graphs in `tts-models/tr`, `onnx/ahenk-cep.json` as `config.json`). Its voice is
synthetic: label what it speaks as AI-generated.

Turkish speaks Antalia-2 Mini by default, a male voice (Cep speaks when one of its styles is
chosen), from
[cloud0day3/antalia-mini](https://huggingface.co/cloud0day3/antalia-mini) (Apache-2.0), as four
ONNX graphs in `tts-models/antalia` (about 50 MB, including its normaliser's data and the CMU
Pronouncing Dictionary under its own BSD-style licence): that folder is staged by copying it. Its voice is
synthetic too.
