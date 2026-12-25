# chibi-tts-win

**日本語** · [English](#english)

日本語の小さな音声合成 [chibi-tts](https://github.com/simulacra-inc/chibi-tts) を、Windows で動かす exe（`chibi-tts-server.exe`）です。Python も GPU も要りません。この PC の中だけで受ける、読み上げのサーバーです。

[simulacra-inc/chibi-runtime](https://github.com/simulacra-inc/chibi-runtime) 0.6.0 のフォークで、公式のものではありません。元のリポジトリが配っているのは、ブラウザと Node.js で動く部品です。Windows の exe は、ここで作って配っています。
版の番号は「元の番号-win.N」です（0.2.1 までは、このフォークだけの番号でした）。リポジトリの名前は 2026 年 12 月 25 日に chibi-runtime から変えました。

### DisplayDeck で使う
**[DisplayDeck](https://willlive.itch.io/displaydeck) 2.4.0（2026 年 12 月 20 日公開）で、この exe の声で知らせを読み上げられます。** ルミナ・サナ・ヒカリ（DisplayDeck のペット）の声は、声を入れた包みに入っています。

1. [Releases](https://github.com/willailora/chibi-tts-win/releases) から zip を落として展開し、`chibi-tts-server.exe` を起動します（黒い窓が開いている間、動いています）。
2. DisplayDeck の設定画面で「ペット → 声 → 声のエンジン」の「エンジンを追加」を押し、種類を「OpenAI 互換」、URL を `http://127.0.0.1:50032` にします。
3. 「声を設定するペット」でペットを選び、「Voice」に声の名前（`lumina`・`sana`・`hikari`・`mio`・`yamato`）を入れます。

### Releases の zip
| zip | 中身 |
|---|---|
| `chibi-tts-server-0.6.0-win.1-windows-x64.zip` | exe・chibi-tts の声のモデル（mio・yamato）・Mecari のモデル（読みとアクセント）・chibi-yomi（英単語の辞書と、Mecari を使わないとき）・読みの表 |
| `chibi-tts-server-0.6.0-win.1-windows-x64-voices.zip` | 上に加えて、ルミナ・サナ・ヒカリの声のモデル（使ってよい範囲は zip の `VOICES.txt`） |

| `chibi-tts-server-0.6.0-win.1-windows-x64-avx2.exe` | AVX2 のある CPU（Intel は第 4 世代〔2013 年〕から、AMD は 2015 年ごろから）向けの、1〜2 割速い exe。zip の `chibi-tts-server.exe` と入れ替えて使います（名前を `chibi-tts-server.exe` に変える） |

声のモデルは 1 つ 5 MB（int8）、読みのモデルは 41 MB（float32）です。zip の exe はどの 64 ビットの CPU でも動きます。

### できること
- **OpenAI 互換の口**: `POST http://127.0.0.1:50032/v1/audio/speech` に `{"input": "文", "voice": "lumina", "speed": 1.0}` を送ると、24 kHz の WAV が返ります。`GET /health` で声の一覧。
- **試しのページ**: ブラウザで `http://127.0.0.1:50032/` を開くと、文を打って声と速さを選んで鳴らせます。どう読んだか（カナとアクセント）も出ます。
- **1 回だけ読む**: `chibi-tts-server.exe --say "こんにちは。" --output hello.wav --voice lumina`
- 作った声はメモリの中で作って返すだけで、どこにも残しません（`--output` のファイルを除く）。127.0.0.1 だけで受け、ほかのサイトのページからの頼みは断ります。
- **読みの表**: exe の隣の `chibi_words.tsv`（AI とのやりとりに出やすい言葉 86 語）と、自分で足す `chibi_words.user.tsv` を、1 行に「表記<タブ>読み」で書きます。書き換えると次の文から使われます。
  英字だけの言葉は chibi-yomi の辞書に、それ以外は読む前に置き換えます。コミットの番号（241d113）は読まず、2026-12-20 は「2026年12月20日」、#123 は「123番」、v5 の v は「ブイ」と読みます。
- **アクセント**: 読みの表の読みに `'` を書くと、そこで音が下がります。Mecari でも chibi-yomi でも効きます。`'` を書かない行は、今までどおり読み手に任せます。

  | 書き方 | 読み方 |
  |---|---|
  | `箸<タブ>ハ'シ` | 「ハ」のあとで下がる |
  | `橋<タブ>ハシ'` | 言葉のあと（「が」「は」など）で下がる |
  | `端<タブ>'ハシ` | 下がらない |

  伸ばす音は「ー」で書きます（京都は `キョ'ート`）。
- **笑い声**: 「えへへ」「あはは」「うふふ」「あっはっは」などを、書いたとおりに、読み上げの言葉より短い音で笑います（0.2.1 では「えへえ」「はははわ」のように、最後の字を助詞に読み違えました）。「えへへと笑った」のように「と」「って」が続くときは、読みだけを直します。`--laugh off` で切れます。

| 引数 | 意味 |
|---|---|
| `--model <ファイルかフォルダー>` | 声のモデル（GGUF）。何度でも。既定は exe の隣の `models` の .gguf 全部。同じ声の名前は先のモデルのもの |
| `--voice <名前>` | 声の名前を送られなかったときの声 |
| `--threads <数>` | 計算に使うスレッドの数（既定は CPU の数と 4 の小さい方） |
| `--priority normal` | 優先度を通常にする（既定は「通常より少し上」。ほかのアプリが CPU を使い切っているときも、声が遅れない） |
| `--port <番号>` | 待ち受けるポート（既定 50032） |
| `--laugh off` | 笑い声をふつうの言葉として読む（既定は on） |
| `--words <tsv>` | 読みの表。何度でも（後のファイルが勝つ） |
| `--reader mecari` か `yomi` | 読み手（既定は Mecari のモデルがあれば Mecari） |
| `--mecari <bin>` | Mecari のモデル（既定は `mecari\mecari_prons_pitch.bin`） |
| `--english dictionary` か `mecari` | Mecari のとき、英単語に chibi-yomi の辞書を使うか（既定は辞書があれば使う） |
| `--yomi <gguf>`・`--yomi-words <tsv>` | chibi-yomi のモデルと英単語の辞書（既定は `yomi\` の中） |

### 読みとアクセント: Mecari
読みとアクセントには、Google の [Mecari](https://github.com/google/mecari)（Apache-2.0）を Rust に移した [mecari-rs](https://github.com/willailora/mecari-rs)（[crates.io](https://crates.io/crates/mecari-rs)）を使います。
exe の隣に `mecari\mecari_prons_pitch.bin`（[models-20261217](https://github.com/google/mecari/releases/tag/models-20261217) の `mecari_prons_pitch.bin.xz` を展開したもの）があれば Mecari、無ければ chibi-yomi で読みます。`--reader yomi` で chibi-yomi に戻せます。

- **C++ と同じ結果**: Rust 版は Google の C++（pymecari 0.3.0 で動かしたもの）と、30,978 文で区切り・読み・アクセントが全部同じでした。ふつうの文 23,978 文と、いろいろな文字をでたらめに混ぜた 7,000 行です。
- **読み違いが減った**: 同じ 411 文を同じ声（mio）で読ませ、Cohere Transcribe 2.0 nano で聞き取った文字の誤り率です（少ないほど良い）。

| 文 | chibi-yomi | Mecari |
|---|---|---|
| 全体（411 文） | 29.96% | **27.79%** |
| 説明書の文（200 文。英語・コード・Markdown を含む） | 39.37% | **36.33%** |
| ふだんの文（100 文） | 5.84% | **5.54%** |
| 数字・英字・記号の文（111 文） | 22.04% | **21.15%** |

  誤り率は、元の文と聞き取った文を NFKC・小文字にして文字と数字だけを残し、編集距離で比べたものです。表記の揺れ（1件・一件、Claude・クロード）も誤りに数えるので値は高めです。列どうしを比べてください。
- **速くなった**（i9-14900K・4 スレッド）:
  - 読みだけ: 1 文 108 ms → 3.2 ms（200 文の平均）。
  - 声を作り終えるまで: 419 ms → 335 ms（上の 411 文の平均。HTTP の往復を含む）。
- Markdown とコードの記号（`*`・`` ` ``・`_`・`|`・`^`・`{`・`}` と、数字の前でない `#`）は声にしません。Mecari はこれらを「アスタリスク」「中括弧」などと読むためです。
- 英単語は、chibi-yomi の英単語の辞書（`yomi\words.tsv`）にあるものを先にカナにします。聞き取りの誤り率は、中括弧を声にしない直しの前の比べで、辞書を使うと 27.91%、使わないと 28.32% でした。`--english mecari` で Mecari だけに任せられます。

### 速さ（i9-14900K。声 int8・読み float32。読みの時間も含む）
| 声の長さ | 1 スレッド | 4 スレッド |
|---|---|---|
| 4.0 秒 | 0.42 秒 | 0.26 秒 |
| 11.5 秒 | 1.35 秒 | 0.75 秒 |

AVX2 向けの exe（4 スレッド）では、4.0 秒が 0.24 秒、11.5 秒が 0.63 秒でした（`RUSTFLAGS=-C target-cpu=x86-64-v3` で作ったもの。AVX2 の無い CPU では動きません）。

### 自分の声を足す
1. [chibi-tts](https://github.com/simulacra-inc/chibi-tts) の `add-voice` で声を足したモデルを作ります（NVIDIA の GPU で速く作るなら [willailora/chibi-tts](https://github.com/willailora/chibi-tts)）。
2. GGUF にします: `uv run --project reference/tts python reference/tts/convert.py <add-voice のモデルのフォルダー> models/<名前>.gguf --weights q8`
3. `models` に置いて exe を起こし直すと、足した声の名前で使えます。

### 足したもの・変えたもの
- `crates/server`: exe（文の分け方・無声化の規則・番号への置き換えは js/frontend.js と chibi_tts.text のとおり。手元の 292 文で、番号と高さが Python 版と同じになることを確かめました）。
- 読みの表のアクセントと笑い声は、元の 0.5.0・0.6.0 が足した仕組み（言葉ごとの読みとアクセント・音ごとの長さ）を、Mecari の読みでも使えるようにしたものです。
- `crates/core` と `crates/tts`: ネイティブ版で、行列の積・注意の頭・音を作る段をスレッドに分けます（WebAssembly 版は 1 スレッドのまま）。スレッドの数を変えても、出る音はビット単位で同じです。

### 作り方
`cargo build --release -p chibi-tts-server`（Rust 1.99）。無保証です。コードの利用条件は元のまま（Apache License 2.0）。exe に入っている部品の利用条件は zip の `THIRD-PARTY-LICENSES.txt`、
声と読みのモデル（[chibi-tts](https://huggingface.co/simulacra-inc/chibi-tts)・[chibi-yomi](https://huggingface.co/simulacra-inc/chibi-yomi)）は元のリポジトリを見てください。
読みの表の一部は [claude_code_stt_irodoritts](https://github.com/azukizuki/claude_code_stt_irodoritts) の tech.txt（MIT。zip の `LICENSE-claude_code_stt_irodoritts.txt`）から取りました。

<a id="english"></a>
**English**

[chibi-tts](https://github.com/simulacra-inc/chibi-tts), a small Japanese speech synthesizer, on Windows as one exe (`chibi-tts-server.exe`): a local speech server that needs no Python and no GPU.

It is a fork of [simulacra-inc/chibi-runtime](https://github.com/simulacra-inc/chibi-runtime) 0.6.0 and not official. Upstream's package runs in the browser and Node.js; the Windows exe is built and released here. Its versions are upstream's number and -win.N (up to 0.2.1 they were its own). The repository was named chibi-runtime until 2026-12-25.

- **[DisplayDeck](https://willlive.itch.io/displaydeck) 2.4.0 (released 2026-12-20) can read its notices with it.** Start the exe, add an engine in DisplayDeck's settings (Pet → Voice → Speech engines → Add engine: type "OpenAI compatible", URL `http://127.0.0.1:50032`), and put a voice name (`lumina`, `sana`, `hikari`, `mio`, `yamato`) in "Voice" under "Pet to configure".
- [Releases](https://github.com/willailora/chibi-tts-win/releases): `chibi-tts-server-0.6.0-win.1-windows-x64.zip` (the exe, chibi-tts with mio and yamato, Mecari's model, chibi-yomi, the reading table) and `...-voices.zip`, which adds the voices of Lumina, Sana and Hikari (see `VOICES.txt` in it for what they may be used for). `...-avx2.exe` is a 10 to 20% faster exe for CPUs with AVX2: rename it to `chibi-tts-server.exe` and put it in place of the zip's.
- `POST /v1/audio/speech` with `{"input", "voice", "speed"}` answers a 24 kHz WAV; `GET /health` lists the voices; `http://127.0.0.1:50032/` is a page to try them, showing the readings; `--say <text> --output <wav>` writes one file.
  Speech is made in memory and only answered; it listens on 127.0.0.1 and refuses requests from other sites' pages.
- Reading tables: `chibi_words.tsv` beside the exe (86 words common in AI replies) and your own `chibi_words.user.tsv`, one "surface<TAB>reading" a line, read again when they change.
  A `'` in a reading says where the pitch falls, with either reader: `箸<TAB>ハ'シ` after ハ, `橋<TAB>ハシ'` after the word, `端<TAB>'ハシ` nowhere. Long vowels are written with ー. A reading without one leaves the accent to the reader, as before.
- Laughs written in kana (えへへ, あはは, うふふ, あっはっは) are read as written and spoken shorter than words are; 0.2.1 took their last kana for a particle (えへえ, はははわ). Before と or って only the reading is given. `--laugh off` turns this off.
- Options: `--model` (files or folders, repeatable; default every .gguf in `models`), `--reader mecari|yomi`, `--mecari <bin>`, `--english dictionary|mecari`, `--voice`, `--threads` (default the smaller of the CPUs and 4), `--priority normal` (by default the server runs a little above normal priority, so the voice is not late while other programs use every core), `--port` (50032), `--laugh off`, `--words`, `--yomi`, `--yomi-words`.
- Reader: [mecari-rs](https://github.com/willailora/mecari-rs) ([crates.io](https://crates.io/crates/mecari-rs)), a Rust port of Google's [Mecari](https://github.com/google/mecari) (Apache-2.0), when `mecari\mecari_prons_pitch.bin` (from `mecari_prons_pitch.bin.xz` of [models-20261217](https://github.com/google/mecari/releases/tag/models-20261217)) is beside the exe; chibi-yomi otherwise or with `--reader yomi`.
  The port gives the same tokens, readings and accents as the C++ (run through pymecari 0.3.0) on 30,978 sentences: 23,978 ordinary ones and 7,000 random mixes of scripts and symbols.
  Read aloud in the same voice (mio) and transcribed by Cohere Transcribe 2.0 nano, 411 sentences gave a character error rate of 27.79% with Mecari against 29.96% with chibi-yomi
  (manual sentences with English, code and Markdown 36.33% / 39.37%, everyday sentences 5.54% / 5.84%, numbers, Latin and symbols 21.15% / 22.04%; NFKC, lower case, letters and digits only, edit distance, so spelling variants such as 1件 and 一件 count as errors).
  On an i9-14900K with four threads, reading takes 3.2 ms a sentence instead of 108 ms (200 sentences), and a whole request 335 ms instead of 419 ms (the 411 sentences, HTTP included).
  Markdown and code marks (`*`, `` ` ``, `_`, `|`, `^`, `{`, `}`, and `#` not before a digit) are not spoken, as Mecari reads them as アスタリスク and so on. English words in chibi-yomi's dictionary (`yomi\words.tsv`) are turned into kana first (27.91% against 28.32% without it, both before braces were kept silent); `--english mecari` leaves them to Mecari.
- On an i9-14900K (voice int8, reader float32, reading included): 4.0 s of speech in 0.42 s on one thread and 0.26 s on four; 11.5 s in 1.35 and 0.75 s. The AVX2 exe took 0.24 and 0.63 s on four threads.
- Your own voice: make it with chibi-tts `add-voice` ([willailora/chibi-tts](https://github.com/willailora/chibi-tts) for an NVIDIA GPU), convert it with `uv run --project reference/tts python reference/tts/convert.py <model folder> models/<name>.gguf --weights q8`, and put it in `models`.
- Changes: accents in the reading table and laughs, which use upstream's given readings (0.5.0) and sound lengths (0.6.0) with Mecari too, `crates/server` (the exe; on 292 sentences its ids and pitch values match chibi-tts's Python), and native builds split products, attention heads and the vocoder's frames across threads with bit-identical output (WebAssembly stays on one thread).
- `cargo build --release -p chibi-tts-server`. No warranty; the code stays under the Apache License 2.0. The crates in the exe are in `THIRD-PARTY-LICENSES.txt`; for the models see [chibi-tts](https://huggingface.co/simulacra-inc/chibi-tts) and [chibi-yomi](https://huggingface.co/simulacra-inc/chibi-yomi); part of the reading table comes from tech.txt of [claude_code_stt_irodoritts](https://github.com/azukizuki/claude_code_stt_irodoritts) (MIT).

---

<p align="center"><img src="assets/banner.png" alt="chibi-runtime" width="768"></p>

<p align="center">The chibi speech and language models in the browser, as small WebAssembly modules written in Rust.</p>

<p align="center">
  <a href="#benchmarks">Benchmarks</a> · <a href="#install">Install</a> · <a href="#quick-start">Quick start</a> · <a href="#your-own-model">Your own model</a> · <a href="#another-reader">Another reader</a> · <a href="#development">Development</a>
</p>

<p align="center">
  <a href="LICENSE"><img alt="License: Apache-2.0" src="assets/badges/license.svg"></a>
  <img alt="Models: asr, tts, yomi and llm" src="assets/badges/models.svg">
  <img alt="WebAssembly: 178 to 302 KB per model" src="assets/badges/wasm.svg">
  <img alt="SIMD on one thread" src="assets/badges/simd.svg">
  <img alt="Rust 2024 edition" src="assets/badges/rust.svg">
</p>

Each npm release pins the Hugging Face revision, size and SHA-256 of every model and dictionary in its catalog.

## Benchmarks

Each model in Chrome on an Apple M5, on one thread: chibi-asr on 500 sentences of JSUT, chibi-tts reading sentences with
chibi-yomi, and chibi-llm replying to 60 prompts. The SIMD column is for browsers without relaxed SIMD.

<table><tr>
<td><img src="assets/benchmarks-speed.png" alt="Times faster than real time in the browser" width="420"></td>
<td><img src="assets/benchmarks-memory.png" alt="WebAssembly memory and model file size" width="420"></td>
</tr></table>

| Model | Weights | Relaxed SIMD | SIMD | Memory | Model file | Module |
|---|---|---|---|---|---|---|
| chibi-asr | int8 | 29.7× real time | 20.6× real time | 61.3 MB | 30.0 MB | 302 KB |
| chibi-tts with chibi-yomi | int4 | 103.2× real time | 47.2× real time | 10.3 MB | 3.1 MB | 178 KB |
| chibi-yomi | int4 | 4.4 ms per sentence | 14.2 ms | 11.1 MB | 6.8 MB | 241 KB |
| chibi-llm | int8 | 16.1 ms per token | 16.3 ms | 88.9 MB | 71.3 MB | 199 KB |

Times faster than real time is the length of the audio divided by the time it took. chibi-asr's includes the half second
of silence it reads on each side of an utterance, and chibi-llm reads a prompt at 1.16 ms per token (1.87 ms with SIMD).

## Architecture

<p align="center"><img src="assets/architecture.png" alt="How chibi-runtime runs the models in a page" width="900"></p>

Each model is a WebAssembly module that runs one model file on one thread, with relaxed SIMD where the browser has it
and SIMD elsewhere; chibi-tts reads its text with chibi-yomi's module. The modules share chibi-core, which reads GGUF
files and multiplies matrices with weights in float32, float16, int8 or int4. Nothing is sent to a server.

## Install

```sh
npm install chibi-runtime
```

The package holds the four modules (1.9 MB in all). In the browser it needs WebAssembly SIMD; Node.js 22 or later also
runs it.

## Quick start

Each model has its own entry, so that a bundler takes only the modules a page uses. `load` fetches the model file from
Hugging Face by name and keeps it in the browser's cache. It checks the size and SHA-256 on every load. If a cached
file fails either check, the loader discards it and tries the download once more.

```js
import { load as loadAsr } from "chibi-runtime/asr";
import { load as loadTts } from "chibi-runtime/tts";
import { load as loadLlm } from "chibi-runtime/llm";

const recognizer = await loadAsr("chibi-asr");               // int8; "chibi-asr:int4" for the smaller file
const result = JSON.parse(recognizer.recognize(samples));    // samples: an Int16Array at 16 kHz
console.log(result.sel, result.kana);                        // the text, and its reading in katakana

const speaker = await loadTts("chibi-tts");                  // reads the text with chibi-yomi
const { audio, sampleRate } = speaker.speak("今日はいい天気ですね。", { voice: "mio" });

const chat = await loadLlm("chibi-llm");
const reply = chat.reply(card, [{ role: "user", content: "ただいま、今日めっちゃ疲れた。" }]);   // card: the character
```

A name alone means int8 for chibi-asr and chibi-llm and int4 for chibi-tts and chibi-yomi; `:int8` or `:int4` picks the
other. `chibi-runtime/yomi` gives chibi-yomi's Reader on its own. Run each model in a Web Worker, as `web/*.worker.mjs`
does, so that the page stays responsive.

`recognize` reads one utterance of up to 20 s. For a microphone, a `Listener` takes the recording as it arrives and gives
each utterance's final text where the speaker pauses:

```js
const listener = recognizer.listen();
const { utterances, partial } = JSON.parse(listener.push(samples));   // for each piece of audio, of any length
const rest = JSON.parse(listener.finish()).utterances;                // when the recording stops
listener.free();
```

`partial` is the text so far of the utterance being spoken. `js/asr.d.ts` says what an utterance holds, and
`web/asr.worker.mjs` and `web/mic.worklet.js` show a microphone feeding one.

To serve the files from your own server, download them in the layout of the Hugging Face repositories, at the revision
`catalog` gives for each, and pass the folder as `base`. Every file a model needs then comes from there, chibi-yomi's
dictionary included, and is checked all the same:

```sh
hf download simulacra-inc/chibi-tts chibi-runtime/chibi-tts-int4.gguf --revision <revision> --local-dir models/chibi-tts
hf download simulacra-inc/chibi-yomi chibi-runtime/chibi-yomi-int4.gguf words.tsv --revision <revision> --local-dir models/chibi-yomi
```

```js
const speaker = await loadTts("chibi-tts", { base: "/models" });
```

`hub` names a mirror of Hugging Face with the same paths and API instead.

## Your own words

Names and other words that chibi-yomi misreads can be given their readings, with or without the accent:

```js
speaker.reader.add_word("深津", "フカ'ツ");                    // one word
speaker.reader.add_dictionary(tsv);                          // a file of them, on top of chibi-yomi's dictionary
speaker.speak(text, { words: [["東雲", "シノ'ノメ"], ["市場", "イチバ"]] });   // for this text alone, before the others
```

A reading is katakana, with ー for a long vowel. `'` comes after the mora the pitch falls after: `フカ'ツ`, `サクラ'` (after
the word) or `'サクラ` (it does not fall). Without `'` chibi-yomi decides the accent, unlike in `layer1` below, where a
phrase without it is flat. A dictionary file has the line `chibi-yomi-words 3`, then a word, a tab and its reading a line.

The longest word at each place is taken, wherever it is written: 京都 is also found in 東京都, so add 東京都 too. English
words of four or more letters are found in any case, and shorter ones and those with digits, such as GPT and iPhone15, as
they are written.

An app that speaks an LLM's replies can have the LLM write the readings of its names and pass them with each text it
speaks. A word that cannot be used throws before any audio is made; `word_error` finds it first:

```js
const words = written.filter(([word, reading]) => !speaker.reader.word_error(word, reading));
```

## Timing

`speed` changes a whole text. `durations` changes single sounds: it gets the symbols of each utterance with the frames that
chibi-tts chose for them, and returns the frames to speak with. A laugh that sounds read out, for one, gets closer to a
laugh when it is shorter:

```js
speaker.speak("えへへ、ほめられちゃった。", {
  durations({ symbols, frames }) {                 // <bos> e h e h e _ h o m e ... _ <eos>, a number of frames for each
    const pause = symbols.indexOf("_");
    return frames.map((n, i) => (i > 0 && i < pause ? Math.round(n * 0.7) : n));
  },
});
```

A frame is `speaker.frameMs` long, 10.7 ms. What to shorten or lengthen, and by how much, depends on the voice, so it is
left to the app, as are any tags such as `<laugh>` in an LLM's reply. `js/tts.d.ts` says what `durations` gets and may
return.

## Your own model

A model you trained or fine-tuned with chibi-asr, chibi-tts (`add-voice` too), chibi-yomi or chibi-llm runs the same
way. Convert its checkpoint with the model's converter in `reference/` of a clone of this repository (uv sets up its
environment), upload the file to a repository on the Hub under `chibi-runtime/`, as the catalog's repositories have it,
and load the repository by its ID:

```sh
cd reference/tts
uv run python convert.py <your checkpoint> chibi-tts-int4.gguf --weights q4
hf upload you/your-chibi-tts chibi-tts-int4.gguf chibi-runtime/chibi-tts-int4.gguf
```

```js
const speaker = await loadTts("you/your-chibi-tts");          // main; { revision } for a branch, tag or commit
```

The converter takes any checkpoint whose config.json the pinned reference package reads, and refuses the others; for
chibi-llm, convert what `chibi-llm vocab` writes. For a repository ID, `load` gets the size and hash from the Hub
(SHA-256 for LFS files, Git blob ID otherwise). Use a trusted Hub and repository and set `revision` to a full commit
ID to keep the model fixed. A chibi-yomi repository may hold its own `words.tsv`; without
one, the Reader uses chibi-yomi's dictionary. To try a file before uploading it, pass its bytes, as in
`loadTts(new Uint8Array(await file.arrayBuffer()))`. Verify any bytes you pass directly before calling `load`.
Writing `base_model: simulacra-inc/chibi-tts` and the tag
`chibi-runtime` in the repository's card lets others find it.

## Another reader

chibi-tts speaks what a reader gives it for each sentence, and the reader need not be chibi-yomi: `load` takes any object
with `read_layer1(sentence)` as `reader`, and then does not fetch chibi-yomi. `layer1` makes what `read_layer1` returns
from a reading written in kana, with `'` after the mora where the pitch falls in its accent phrase, `/` between accent
phrases and `_` at a pause:

```js
import { load, layer1 } from "chibi-runtime/tts";

const reader = {
  read_layer1(sentence) {
    const reading = g2p(sentence);               // yours: 箸を持って、橋を渡る。 -> ハ'シヲ/モ'ッテ_ハシ'ヲ/ワタル
    return layer1(reading, { sentence });        // the sentence gives the final mark: 。 ？ or ！
  },
};
const speaker = await load("chibi-tts", { reader });
```

A phrase without `'` is flat, and `'` at a phrase's end is a fall after its last mora. Write a long vowel with ー
(トーキョー); トウキョウ is spoken as it is written. `read_layer1` is called for one sentence at a time, in NFKC, and
returns at once, not a promise. `js/tts.d.ts` describes what it returns, for a reader that makes it without `layer1`.
A reader that also has `read_layer1_with_words(sentence, words)` takes the `words` given to `speak`; with any other,
`words` throws. Of the readers below, only chibi-yomi takes them.

Two packages are such readers, each used as `load("chibi-tts", { reader: await loadMecari() })`:

| Reader | Package | Download | A sentence | Memory |
| --- | --- | --- | --- | --- |
| chibi-yomi, the default | chibi-runtime | 7.0 MB | 8.1 ms | 11 MB |
| [Mecari](https://github.com/google/mecari), Google's | [chibi-runtime-mecari](mecari/), `loadMecari` | 25.3 MB | 3.3 ms | 139 MB |
| [LexiBit-Yomi](https://github.com/sizumita/lexibit-yomi), sizumita's | [chibi-runtime-lexibit](https://www.npmjs.com/package/chibi-runtime-lexibit), `loadLexiBit` | 2.7 MB | 2.9 ms | 37 MB |

chibi-runtime-lexibit is maintained by its author, and its model and dictionary are under CC BY-SA 4.0.
[examples/readers/](examples/readers/) is a page that speaks a text with each reader, side by side, and says how these were
measured.

## Development

```sh
git clone https://github.com/simulacra-inc/chibi-runtime.git
cd chibi-runtime
rustup target add wasm32-unknown-unknown
cargo install wasm-bindgen-cli --version 0.2.130 --locked
node tools/build.mjs        # dist/<model>/web/<simd|relaxed>/
node tools/mecari.mjs       # mecari/google/, the files of Google's that chibi-runtime-mecari runs
npm install --prefix mecari # chibi-runtime, linked, for mecari/'s tests
node --test                # model downloads, cache checks and readings
node tools/serve.mjs        # http://127.0.0.1:8800/, a page that tries the models
```

The page lists the model files written in `models.local.json`, which stays out of Git:

```json
[{ "id": "tts-small", "family": "tts", "label": "int4", "path": "~/models/chibi-tts-int4.gguf" }]
```

The build of a release's tag gives the same bytes as its npm package, from 0.3.0 on: `diff -r` its `dist/` with the
package's to check. [reference/](reference/) converts the checkpoints of the model repositories and compares the runtimes
with their Python packages. With float32 files the runtimes give the same texts, readings, durations and replies.

## Acknowledgements

- The model files use the [GGUF](https://github.com/ggml-org/ggml/blob/master/docs/gguf.md) format of ggml (MIT) and its
  Q8_0 and Q4_1 blocks.
- [wasm-bindgen](https://github.com/wasm-bindgen/wasm-bindgen) and [serde_json](https://github.com/serde-rs/json) (MIT or
  Apache-2.0).
- The page uses [M PLUS Rounded 1c](https://fonts.google.com/specimen/M+PLUS+Rounded+1c) (SIL Open Font License).
- The benchmarks use [JSUT](https://sites.google.com/site/shinnosuketakamichi/publication/jsut) basic5000.

## License

The code is under the Apache License 2.0 ([LICENSE](LICENSE)). Each model's weights have the license of its repository.
