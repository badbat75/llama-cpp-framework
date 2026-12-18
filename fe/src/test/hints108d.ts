// Generated from fe/briefs/108-default-box.md section 4 (DB108d.5): the exact
// strings the hints and the default words take, `strata-entry-gpu-hint` left out
// (question 5.3). Display text under test, so it is a literal, not read from the
// strings file.
export const HINTS_108D: Record<string, string> = {
  'server-cpu-threads-hint':
    "How many CPU threads generate tokens. More won't help once the GPU is the limit.\ndefault = the physical core count (llama.cpp's own); on Linux with a hybrid Intel CPU, the performance cores only. Maximum = the logical processors of the computer running the server.\nFlag: --threads",
  'server-snapshot-folder-hint':
    "Where snapshots go. A snapshot is about the size of the KV cache in use: it grows with the tokens actually in the conversation, NOT with Context size (a model's guide gives its size per token). Expect more on a hybrid model or with a drafter.\ndefault = the instance's own state folder, the framework's: /var/lib/private-ai/.local/share/private-ai/state/<id> on Linux, %ProgramData%\\llama.cpp\\state\\<id> on Windows. Both are on the system drive: point it at a data disk if that is tight.\nThe folder is created at launch: llama.cpp refuses to start without it.\nFlag: --slot-save-path",
  'server-log-level-hint':
    "How much llama-server writes to its log. Each level includes the ones below it: OUTPUT:0 writes almost nothing, DEBUG:5 everything.\ndefault = TRACE:4, the framework's (llama.cpp's own is INFO:3); it records each request in the instance's log. DEBUG:5 also logs the per-tensor lines tools\\report-memory.ps1 reads.\nFlag: --log-verbosity",
  'strata-server-backend-hint':
    "The Strata build that runs the instance: HIP for AMD cards, CUDA for NVIDIA cards. Only the builds installed on this node are listed.\ndefault = the only build installed, the framework's. With two installed you must choose.\nKey: Backend",
  'strata-server-parallel-hint':
    "How many requests the engine works on at once (its slots).\ndefault = 1, one request at a time, per Strata's Terminal.\nKey: Parallel",
  'strata-server-shutdown-hint':
    "How long a stop waits for requests in progress to finish before the engine is stopped, from 0 to 300 seconds. 0 stops at once.\ndefault = 30 seconds, the framework's (Strata's Terminal also waits 30).\nKey: ShutdownTimeout",
  'strata-server-hosts-hint':
    "The host names the server accepts in a request's Host header, separated by commas. It stays empty unless a client calls the instance by a name.\ndefault = localhost, names ending in .localhost and IP addresses only, per Strata's Terminal; that is what the gateway uses.\nKey: AllowedHosts",
  'model-profile-gpu-layers-hint':
    "How many of the model's layers run on the GPU. The rest stay on the CPU: less VRAM, slower.\nSlider maximum = all layers, once the model file is read.\ndefault = auto (llama.cpp's own): with Fit to VRAM on, as many layers as fit; with it off, all layers, and a model too big for the GPU fails to load.\nFlag: --n-gpu-layers",
  'model-profile-context-size-hint':
    "How many tokens of conversation the model can hold. Bigger = longer history, more VRAM for the KV cache. It can be divided among requests: see Parallel slots.\ndefault = the context the model was trained with (llama.cpp's own); with Fit to VRAM on, cut down to what fits, never below Fit min context. 0 asks for the full trained context and turns that cut off.\nFlag: --ctx-size",
  'model-profile-cache-ram-hint':
    "How much RAM may hold past prompts for reuse, in MiB, so they need not be read again. Context checkpoints count against it: on a large hybrid model with long prompts and several slots, old prompts are dropped sooner than their KV size suggests.\ndefault = 8192 MiB (llama.cpp's own), 0 on a decision model. 0 = off, -1 = no limit.\nFlag: --cache-ram",
  'strata-entry-context-hint':
    "The largest context the engine holds, in tokens.\ndefault = 4096 (the engine's own).\nKey: max-context (flag --max-context)",
  'strata-entry-kv-hint':
    "The format of the KV cache: int8, q4_0, k8v4 or fp16.\ndefault = fp16 (the engine's own); Strata's Terminal writes int8 when it sets a model up.\nKey: kv (flag --kv)",
  'strata-entry-prefill-hint':
    'How many prompt tokens are read at a time: a number, auto, auto:16384 or auto:32768.\ndefault = the engine decides; Strata states no value.\nKey: prefill (flag --prefill)',
  'strata-entry-reserve-hint':
    "Memory left unused on each card, in MiB, for the system and the engine's working buffers.\ndefault = 700 MiB, per Strata's Terminal (the engine states no value); the framework also writes 700 when the picture reader shares the card.\nKey: vram-reserve-mib (flag --vram-reserve-mib)",
  'strata-entry-conv-mib-hint':
    "The size of the engine's conversation cache, in RAM, in MiB.\ndefault = 40% of the RAM free after the model loads, at most 8192 (the engine's own); on a computer with much RAM, Strata's Terminal passes a larger budget. 0 = off.\nKey: conversation-cache-mib (flag --conversation-cache-mib)",
  'strata-entry-conv-slots-hint':
    "How many conversation snapshots the cache holds.\ndefault = 4 (the engine's own).\nKey: conversation-cache-slots (flag --conversation-cache-slots)",
  'strata-entry-mmap-hint':
    "Read the experts from the model file as needed, instead of loading them into RAM.\ndefault = off (the engine's own): the experts are loaded into RAM, and read from the file when RAM is short. on = read them from the file. off = load them into RAM.\nKey: mmap-experts (flag --mmap-experts)",
  'strata-entry-adapt-every-hint':
    "How often the engine re-balances which experts stay on the card, in steps; the engine's tuner uses 1 to 4.\ndefault = the engine's own rule, per Strata's Terminal.\nKey: adapt-every (flag --adapt-every)",
  'strata-entry-adapt-swaps-hint':
    "How many experts it may swap each time; the engine's tuner uses 80 to 160.\ndefault = the engine's own rule, per Strata's Terminal.\nKey: adapt-swaps (flag --adapt-swaps)",
  'strata-model-shape-hint':
    "Which engine program runs the model: default is the general engine, the others are special programs built for one model family.\ndefault = the general engine, the framework's.\nKey: shape",
  'strata-model-spec-hint':
    'How many tokens the speculative draft proposes at once. Larger windows are slower when the drafts miss.\ndefault = the engine decides; Strata states no value (its setup writes 4).\nKey: spec (flag --spec)',
  'strata-model-spec-min-p-hint':
    'The least confidence, from 0 to 1, a drafted token needs to be proposed.\ndefault = the engine decides; Strata states no value (its setup writes 0.5).\nKey: spec-min-p (flag --spec-min-p)',
  'strata-model-sampling-hint':
    "The defaults for a request that sends none. A client that sends its own value overrides them.\ndefault = the model card's value for the model family (Arch; Qwen3.8-Flash-Next's card when Arch is empty), per Strata's Terminal; min-p 0, repetition penalty 1 and presence penalty 0 where the card names none.\nRanges: temperature and presence penalty 0 or more; top-p above 0 to 1; top-k 1 to 64; min-p 0 to 1; repetition penalty above 0.",
  'strata-model-effort-hint':
    "The reasoning level for a request that names none, in the engine's own words, such as low.\ndefault = none: the chat template's own behaviour, per Strata's Terminal.\nKey: reasoning-effort",
  'strata-model-arch-hint':
    "The model family, such as qwen35moe, which selects the model card's sampling defaults. Leave empty unless the model's setup names it.\ndefault = Qwen3.8-Flash-Next's card (qwen4exp), per Strata's Terminal.\nKey: arch",
  'strata-model-tokenizer-hint':
    "The tokenizer's folder.\ndefault = the tokenizer folder inside the pack, the framework's.\nKey: tokenizer",
  'strata-entry-replicas-hint':
    "Data-parallel replicas of the model.\ndefault = off, per Strata's Terminal.\nKey: replicas",
  'strata-entry-vision-hint':
    "Lets the model read pictures with a separate reader process. Needs the picture projector file set in the model profile.\ndefault = off, the framework's.\nKey: vision",
}

export const WORDS_108D: Record<string, string> = {
  'field-default-words-hosts': 'localhost and IP addresses',
  'field-default-words-off': 'off',
  'field-default-words-engine': 'the engine decides',
  'field-default-words-conv-mib': 'from free RAM, up to 8192',
  'field-default-words-card': "the model card's",
}
