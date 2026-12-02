# Hex for Windows

Hold a key, speak, and the text appears wherever your cursor is. This fork of
[Hex](https://github.com/anomalyco/hex) adds **ChatGPT and Gradium
speech-to-text**, a **vocabulary that learns from your corrections**, snippets,
an AI formatting pass, and a Windows installer you can download from
[Releases](https://github.com/youssbm/hex/releases/latest).

<img src="docs/images/windows-general.png" width="760" alt="Hex's General pane: enabled, hold Right Ctrl to dictate, OpenAI STT as the speech model, launch at login on">

- **Dictate anywhere.** Hold the shortcut, talk, let go. Hex pastes into
  whatever app has focus.
- **Pick your engine.** ChatGPT (OpenAI STT) or Gradium in the cloud, or
  Parakeet on your own computer.
- **Teach it your words.** Names, products and jargon get spelled right, and
  Hex learns from the fixes you make.
- **Save what you type all the time.** Say "my email" and the address appears.
- **Optionally clean it up** with a model running in OpenCode before it pastes.

## Install on Windows

1. Download **`hex-setup-3.4.1-windows-x64.exe`** from the
   [latest release](https://github.com/youssbm/hex/releases/latest) and run it.
2. If Windows SmartScreen says it protected your PC, choose **More info**, then
   **Run anyway**. The setup is not code-signed.
3. Open Hex from the Start menu. It lives in the system tray.

The installer is per-user: no administrator rights, files in `%APPDATA%\hex`,
and `hex` added to your `PATH`. Run a newer setup over an old one to upgrade;
settings, history and models stay. This build does not check for updates itself.
Uninstall from Settings › Apps; your settings are kept.

`SHA256SUMS.txt` on the release page has the checksums. Windows x64 only: this
fork does not build macOS, Linux or ARM64 releases (use
[upstream's downloads](https://github.com/anomalyco/hex#downloads) for those).

## Speech models

The picker in Settings offers three models.

<img src="docs/images/windows-speech-models.png" width="760" alt="The speech model picker comparing Gradium and OpenAI STT: both send the clip to the cloud with Parakeet as the offline fallback, 44 languages, both read your vocabulary">

| Model | Where it runs | Sign in with |
| --- | --- | --- |
| **OpenAI STT** (ChatGPT) | OpenAI's servers | your ChatGPT session, or an OpenAI API key |
| **Gradium** | Gradium's servers | a Gradium API key (`gsk_…`) |
| **Parakeet** | your computer | nothing; it is a download |

Gradium is a speech-to-text service, so it turns your voice into text; Hex does
not use it to speak.

**OpenAI STT** can use the sign-in the ChatGPT desktop app and Codex CLI keep in
`~/.codex/auth.json`, so a ChatGPT account is enough. Hex renews that session's
token in the background before it expires, so dictation doesn't quietly drop
back to Parakeet. Or sign in with an `OPENAI_API_KEY`.

**Gradium** takes an API key, pasted into the sign-in sheet or set as
`GRADIUM_API_KEY`. Your terms ride along as keywords so it misses them less
often.

Click **Sign in** under a model to connect it. Keys and sessions are saved on
this computer only.

**Cloud models send each dictation's audio to the provider.** Parakeet never
does. Keep Parakeet downloaded: it is the offline fallback, and Hex needs a
local model installed to dictate at all. Both cloud models transcribe 44
languages and read your vocabulary.

<details>
<summary>Config files</summary>

Both are normally written by the sign-in sheet, in `%APPDATA%\hex`.

`openai-stt.json`:

```json
{ "backend": "codex_session", "model": "gpt-4o-mini-transcribe", "language": "en", "auth_path": "", "api_key": "" }
```

`gradium.json`:

```json
{ "api_key": "gsk_…", "language": "en", "model": "default", "boost": 3, "learn": true, "corrections": { "fonon": "Phonon" } }
```

With `OPENAI_API_KEY` set and no `openai-stt.json`, OpenAI STT uses the API key.

</details>

## Vocabulary that learns

Add the names, products and jargon Hex should spell right, each with the ways
it tends to be misheard.

<img src="docs/images/windows-vocabulary.png" width="760" alt="The Vocabulary pane: two switches, a Learning card showing 17 learned corrections, and a list of terms with their sounds-like spellings">

- **Terms and "sounds like".** `Kubernetes` with `cooper nettys, kubernetties`:
  whenever the speech model writes the misheard spelling, Hex fixes it.
- **Use vocabulary** turns the whole thing on or off: recognition hints,
  corrections, rewriting prompts and search.
- **Learn from edits.** When you fix a word right after dictating, Hex notices
  the change, asks the Post Transcription model whether it is a name worth
  keeping, and remembers it.
- **The Learning card** shows how many corrections Hex has learned and the one
  it fixes most.
- Learned corrections apply to every transcript. Terms are ranked by how often
  they turn up, and the most used go to the speech model first, as OpenAI
  prompt context or as Gradium keywords. The list is shared with the local
  Parakeet model when Labs › Vocabulary help is on.

Hex keeps up to 500 corrections and 200 learned terms, and sends Gradium its 64
strongest keywords.

## Snippets

Speak a short phrase and Hex pastes the saved text: an email, a link, an
address, a signature.

<img src="docs/images/windows-snippets.png" width="760" alt="The Snippets pane: my website, my email, my calendar, my address and sign off, each pointing at the text Hex pastes">

## Post Transcription

Optionally, Hex sends the finished transcript to a model running in
[OpenCode](https://opencode.ai) and pastes the cleaned-up version: filler words
gone, punctuation and numbers fixed, names kept. You write the instructions. If
the model fails or is slow, Hex pastes the original transcript, so a dictation
is never lost. It adds a few seconds, and it needs OpenCode running.

<img src="docs/images/windows-post-transcription.png" width="760" alt="The Post Transcription pane: OpenCode connected, a formatting model, the on switch, and editable instructions">

Other text steps, in Output and under Labs: replace words, spoken punctuation
turned into symbols, an "end with a dot" switch, and your own scripts.

## More

- **Launch at login** is a Startup shortcut, so it shows up under
  Settings › Apps › Startup, and that switch is the one Hex reads.
- **History** keeps your dictations, searchable, for 7 days by default.
- **Modes** use different steps per app or website.
- **Annotate** records the screen while you draw and talk.
- **Labs** holds experimental features, off by default.
- **Local API and [TypeScript SDK](sdk/typescript/README.md)** transcribe with
  the same models, for your own tools.

## Command line

`hex` controls the running app:

```powershell
hex status                       # model, listener, update state
hex launch-at-login              # report; add on or off to change it
hex window show vocabulary       # open a pane: settings, models, modes,
                                 # snippets, vocabulary, post-transcription, history
hex transcribe meeting.m4a       # print a recording's transcript
```

See [`docs/cli.md`](docs/cli.md) for the rest, and [`docs/`](docs/README.md) for
everything else.

## Building and releasing

Releases are built on GitHub. Run the **Release Windows** workflow from
[Actions](https://github.com/youssbm/hex/actions/workflows/release-windows.yml)
with the version from `Cargo.toml`. It compiles Hex, builds the installer,
tests install, reinstall, upgrade and uninstall on a Windows runner, and
publishes the release with its checksums. Notes live in
`docs/releases/<version>.md`.

To build from source on Windows, see
[Requirements for source builds](docs/windows.md#requirements-for-source-builds).

## Credits

Hex is by [Anomaly](https://github.com/anomalyco/hex); this fork adds the
cloud speech models, vocabulary learning, snippets, post transcription and the
Windows startup fix on top of it. MIT licensed.
