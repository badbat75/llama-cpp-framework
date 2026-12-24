// Test helpers for the web UI: a fake bff behind a mocked fetch (no network),
// the English texts of the design brief, and the hash route of the page.
// The shapes are those of fe/briefs/api-contract.md.
import { expect, test, vi } from 'vitest'
import { waitFor, within } from '@testing-library/react'
import { fakeStream, trafficEvent } from './stream.ts'

/**
 * The English of the strings keys the tests read, as the design brief gives
 * them (fe/briefs/01-server.md, section 5.5, and the keys that stay;
 * fe/briefs/02-models.md, section 2.7). The tests assert these texts, so a
 * test does not depend on en_US.json holding the key yet.
 */
export const EN: Record<string, string> = {
  // Brief 98 (amended 089c6f2c): the engine names are strings, keyed by the engine id.
  'engine-name-llama.cpp': 'llama.cpp',
  'engine-name-strata': 'Strata',
  // Brief 98 (S7wa, fe/briefs/98-strata-web-ui.md section 3): the engine choice,
  // the engine line, the Strata instance note and the not-installed notices.
  'engines-unread':
    'The installed engines could not be read, so new items are made for llama.cpp.',
  'create-engine': 'Engine',
  'engine-suffix': '{0} ({1})',
  'server-profile-engine': '{0} server profile',
  'instance-profile-engine': '{0} instance profile',
  'entry-engine': '{0} configuration',
  'model-source-defaults': 'An empty profile',
  'model-profile-strata-note':
    'A Strata model profile starts empty. Name its pack and its model files on its page; Strata prepares them for the engine when the model is first added to an instance profile.',
  'instance-strata-port-note':
    "This instance's own port takes no API key. Clients should use the gateway, which holds the node's keys.",
  'instance-strata-gateway-link': 'Gateway',
  'server-profile-engine-unavailable':
    '{0} is not installed on this node, so no instance can run this server profile until it is installed again.',
  'entry-engine-unavailable':
    '{0} is not installed on this node, so this configuration cannot be served until it is installed again.',
  'api-strata-one-address':
    'A Strata instance listens on one address: choose one interface address, or all addresses.',
  'api-strata-bind-interface-absent':
    'The interface {0} has no address on this machine. Choose an interface that is up, or all addresses.',
  // Brief 98b (S7wb, fe/briefs/98b-strata-server-profile.md section 3): the Strata
  // server profile page. The en_US.json keys these name are the coder's to add.
  'strata-backend-hip': 'AMD (HIP)',
  'strata-backend-cuda': 'NVIDIA (CUDA)',
  'strata-backend-not-installed': '{0} (not installed)',
  'strata-server-backend': 'Backend',
  'strata-server-backend-hint':
    "The Strata build that runs the instance: HIP for AMD cards, CUDA for NVIDIA cards. The list has the builds installed on this node, and the profile's own build marked (not installed) when it is missing: choose an installed one to run the instance.\ndefault = the only build installed, the framework's. With two installed you must choose.\nKey: Backend",
  'strata-server-parallel': 'Parallel requests',
  'strata-server-parallel-hint':
    "How many requests the engine works on at once (its slots).\ndefault = 1, one request at a time, per Strata's Terminal.\nKey: Parallel",
  'strata-server-shutdown': 'Stop wait',
  'strata-server-shutdown-hint':
    "How long a stop waits for requests in progress to finish before the engine is stopped, from 0 to 300 seconds. 0 stops at once.\ndefault = 30 seconds, the framework's (Strata's Terminal also waits 30).\nKey: ShutdownTimeout",
  'strata-server-hosts': 'Allowed host names',
  'strata-server-hosts-hint':
    "The host names the server accepts in a request's Host header, separated by commas. It stays empty unless a client calls the instance by a name.\ndefault = localhost, names ending in .localhost and IP addresses only, per Strata's Terminal; that is what the gateway uses.\nKey: AllowedHosts",
  'strata-server-answer-room': 'Keep room for the answer',
  'strata-server-answer-room-hint':
    'When a model thinks before it answers and the client caps the reply, the engine closes the thinking early enough to leave the answer a share of the cap.\ndefault and on = keep the room. off = the thinking may use the whole cap, and the answer may be cut off.\nKey: AnswerRoom',
  'strata-server-close-retry': 'Close an unfinished thinking',
  'strata-server-close-retry-hint':
    'When a reply stops while the model is still thinking, so the client would get no answer, the engine closes the thinking once and lets the model answer.\ndefault and off = do not. on = do.\nKey: ReasoningCloseRetry',
  'option-choose': 'choose',
  'api-strata-backend-unset':
    'Two Strata builds are installed ({0} and {1}): choose the Backend.',
  'strata-server-backend-missing': 'This build is not installed on this node.',
  'api-strata-backend-not-installed':
    'The Strata build {0} is not installed on this node.',
  // Brief 98c (S7wc, fe/briefs/98c-strata-model-profile.md section 4): the Strata
  // model profile page's texts.
  'strata-model-files': 'Model files',
  'strata-model-speculation': 'Speculation',
  'strata-model-incomplete':
    'This model profile cannot start an instance until its pack and its model file are named.',
  'strata-model-shape': 'Shape',
  'field-default-words-hosts': 'localhost and IP addresses',
  'field-default-words-off': 'off',
  'field-default-words-engine': 'the engine decides',
  'field-default-words-conv-mib': 'from free RAM, up to 8192',
  'field-default-words-llama': 'llama.cpp chooses',
  'field-default-words-parallel': 'auto: 4 slots, one shared cache',
  'field-default-words-no-limit': 'no limit',
  'field-default-words-model': 'read from the model',
  'strata-model-shape-general': 'general',
  'strata-model-shape-hint':
    "Which engine program runs the model: default is the general engine, the others are special programs built for one model family.\ndefault = the general engine, the framework's.\nKey: shape",
  'strata-model-arch': 'Architecture',
  'strata-model-arch-hint':
    "The model family, such as qwen35moe, which selects the model card's sampling defaults. Leave empty unless the model's setup names it.\ndefault = Qwen3.8-Flash-Next's card (qwen4exp), per Strata's Terminal.\nKey: arch",
  'strata-model-pack': 'Pack',
  'strata-model-pack-hint':
    "Required to start. The folder of Strata's repacked weights, with the tokenizer inside it.\nKey: pack (flag --pack)",
  'strata-model-native': 'Model file',
  'strata-model-native-hint':
    "Required to start. The first file of the model's GGUF. A model in several parts names the first part.\nKey: native (flag --native)",
  'strata-model-ple': 'Per-layer embeddings file',
  'strata-model-ple-hint':
    "The GGUF with a Gemma-style model's per-layer embeddings. Empty for other models.\nKey: ple-gguf (flag --ple-gguf)",
  'strata-model-dense': 'Dense weights file',
  'strata-model-dense-hint':
    "A GGUF with the model's dense weights, for the models whose setup names one.\nKey: native-dense-gguf (flag --native-dense-gguf)",
  'strata-model-mtp': 'Multi-token prediction',
  'strata-model-mtp-hint':
    'The multi-token prediction head: for some models the path of its file, for others a number from 1 to 3. Empty turns it off for a model that has none.\nKey: mtp (flag --mtp)',
  'strata-model-expert': 'Expert profile',
  'strata-model-expert-hint':
    "The file listing a mixture-of-experts model's hot experts, so the engine keeps those on the card. Empty for a dense model.\nKey: expert-profile (flag --expert-profile)",
  'strata-model-expert-save': 'Expert profile output',
  'strata-model-expert-save-hint':
    "When set, the engine writes the expert profile it learns here. The path must be absolute and under the node's models folder or the instance's state folder.\nKey: expert-profile-save (flag --expert-profile-save)",
  'strata-model-tokenizer': 'Tokenizer folder',
  'strata-model-tokenizer-hint':
    "The tokenizer's folder.\ndefault = the tokenizer folder inside the pack, the framework's.\nKey: tokenizer",
  'strata-model-mmproj': 'Picture projector file',
  'strata-model-mmproj-hint':
    'The multimodal projector the picture reader needs. Set it to turn vision on in a configuration.\nKey: mmproj',
  // Brief 98c section 4 (placeholders): what an empty path row says.
  'strata-model-arch-placeholder': 'none',
  'strata-model-pack-placeholder': 'not set',
  'strata-model-native-placeholder': 'not set',
  'strata-model-ple-placeholder': 'none',
  'strata-model-dense-placeholder': 'none',
  'strata-model-mtp-placeholder': 'off',
  'strata-model-expert-placeholder': 'none',
  'strata-model-expert-save-placeholder': 'not saved',
  'strata-model-tokenizer-placeholder': "the pack's tokenizer",
  'strata-model-mmproj-placeholder': 'no picture reader',
  'strata-model-spec': 'Draft window',
  'strata-model-spec-hint':
    'How many tokens the speculative draft proposes at once. Larger windows are slower when the drafts miss.\ndefault = the engine decides; Strata states no value (its setup writes 4).\nKey: spec (flag --spec)',
  'strata-model-spec-min-p': 'Draft confidence',
  'strata-model-spec-min-p-hint':
    'The least confidence, from 0 to 1, a drafted token needs to be proposed.\ndefault = the engine decides; Strata states no value (its setup writes 0.5).\nKey: spec-min-p (flag --spec-min-p)',
  'api-strata-model-key-missing':
    'This Strata model profile has no {0}, which its settings need.',
  'api-strata-shape-engine':
    'The shape {0} has no single engine program in the installed {1} build.',
  'api-strata-shape-key':
    'The shape {1} does not take the key {0}. Clear it, or choose another shape.',
  'api-strata-kv-value':
    'The shape {1} does not take kv = {0}. Choose one of its formats.',
  'strata-model-tokenizer-hint-own':
    "The tokenizer's folder. Required to start: the {0} program reads no pack, so it needs this folder named.\nKey: tokenizer",
  'strata-model-incomplete-own':
    'This model profile cannot start an instance until its model file and its tokenizer folder are named.',
  'strata-model-pack-hint-shape':
    "The folder of Strata's repacked weights. The {0} program reads no pack: clear it.\nKey: pack (flag --pack)",
  'strata-model-pack-hint-nemochonk':
    "Required to start. The model's .strata file.\nKey: pack (flag --model)",
  'strata-model-native-hint-shape':
    "The first file of the model's GGUF. The {0} program reads no GGUF: clear it.\nKey: native (flag --native)",
  'strata-model-arch-hint-nemochonk':
    "The model family, which selects the model card's sampling defaults. Leave it empty.\ndefault = nemochonk, the framework's.\nKey: arch",
  'strata-model-tokenizer-hint-nemochonk':
    "Required to start. The tokenizer's folder. Name it here even when it sits beside the pack.\nKey: tokenizer",
  'strata-model-mmproj-hint-nemochonk':
    "The model's vision .strata file. Set it to turn vision on in a configuration.\nKey: mmproj",
  'strata-model-incomplete-nemochonk':
    'This model profile cannot start an instance until its pack and its tokenizer folder are named.',
  'strata-entry-gpu-hint-nemochonk':
    'The card this model runs on. This program uses one card: check more only to run a copy on each with Replicas.\ndefault = one card, the first that can run the model.\nKey: gpu',
  'strata-entry-gpu-one-nemochonk':
    'The model runs on one of the checked cards. The others are used only by Replicas.',
  'strata-entry-context-hint-nemochonk':
    "The largest context the engine holds, in tokens. The model takes up to 1048576; Strata's own setup uses 131072.\ndefault = 8192 (the engine's own).\nKey: max-context (flag --ctx)",
  'strata-entry-conv-mib-hint-nemochonk':
    "RAM for parked conversations, in MiB. Going back to a parked conversation does not read it all again.\ndefault = off (the engine's own).\nKey: conversation-cache-mib (flag --conversation-cache-mib)",
  'strata-entry-conv-slots-hint-nemochonk':
    "How many conversations can be parked at once. It has no effect while the conversation cache size is off.\ndefault = 12 (the engine's own).\nKey: conversation-cache-slots (flag --conversation-cache-slots)",
  'strata-entry-min-free': 'Free RAM to keep',
  'strata-entry-min-free-hint':
    "RAM left free for the rest of the machine, in MiB: a conversation is not parked if that would leave less.\ndefault = 2560 (the engine's own).\nKey: conversation-cache-min-free-mib (flag --conversation-cache-min-free-mib)",
  'strata-entry-ram-gib': 'RAM for experts',
  'strata-entry-ram-gib-hint':
    "RAM set aside at the start for the experts the card has no room for, in GiB. With 0 they are read from the pack when needed: slower, but the RAM stays free for parked conversations.\ndefault = 0, the framework's.\nKey: ram-gib (flag --ram-gib)",
  'strata-entry-ram-gib-fills':
    'This is not a limit: above 0 the engine also loads the remaining experts into free RAM, until about 4 GiB is left. Use 0 to keep the RAM for parked conversations.',
  'strata-shape-fewer':
    'The {0} program takes fewer settings: only those are shown.',
  'strata-shape-not-taken-default':
    'The {0} program does not take this setting. Tick default before saving.',
  'strata-shape-not-taken':
    'The {0} program does not take this setting. Clear it before saving.',
  'strata-shape-kv-not-taken':
    'The {0} program does not take the format {1}. Choose one of its formats, or tick default.',
  'strata-shape-unknown':
    "The model profile could not be read, so this page cannot tell the model's shape: every setting is shown, and a start refuses those the shape does not take.",
  'api-strata-write-path':
    "{0} = `{1}` must be an absolute path with no .., inside the node's models folder or the instance's state folder.",
  'api-strata-sampling-out-of-range':
    '{0} = `{1}` is outside what the engine takes: temperature and presence penalty 0 or more, repetition penalty above 0, top-p above 0 to 1, min-p 0 to 1.',
  'api-model-profile-unknown-key': '{0} is not a Strata model profile setting.',
  'api-server-unknown-key': '{0} is not a Strata server profile setting.',
  'app-name': 'Private AI Framework',
  'page-title': '{0} | Private AI Framework',
  'skip-to-content': 'Skip to content',
  'nav-label': 'Main',
  'nav-menu': 'Menu',
  'theme-dark': 'Dark theme',
  'nav-overview': 'Overview',
  // Brief 20 section 2 (slice N1): "Nodes" replaces "Instances" (nav-instances
  // is removed with that slice), the host entry falls back to "This node", and
  // an instance link carries its server profile twice, once for the reader and
  // once for the eye.
  'nav-nodes': 'Nodes',
  'nav-this-node': 'This node',
  // Brief 78 (GN.10): the Gateway entry moves under the node's name, so the
  // key leaves the Settings block for the nav's block: with the App.tsx
  // change `nav-settings-gateway` left this mirror and en_US.json, and
  // `nav-node-gateway` landed in both with it.
  'nav-node-gateway': 'Gateway',
  // Brief 16, slice 17f (section 2): the instance's name and the id shown
  // beside it. 17f.11 takes `nav-instance-profile` and
  // `nav-instance-profile-shown` out of the strings file: 17f.2 makes the menu
  // entry the name only, so the mirror no longer carries them either.
  'instance-name-auto': '{0} :{1}',
  // Brief 16, slice 17f2 (17f2.10): the display name, set from the heading.
  // The seven keys 17f's Rename form used (`instance-rename`, `instance-label`,
  // `instance-label-hint`, `instance-label-save`, `instance-label-saving`,
  // `instance-label-saved`, `instance-label-cleared`) leave the strings file
  // with it, so the mirror drops them too; `instance-label-cancel` stays.
  // 17f2.10 also reads `instance-name` as "ID", the field of 17c's create
  // form: that form is not built, the key is not in the strings file, so the
  // mirror does not carry it either.
  'instance-name-edit': 'Edit display name',
  'instance-name-label': 'Display name',
  // Brief 28 (V2c): the hint names the automatic name only, no id.
  'instance-name-hint':
    'Shown in the menu, on the overview and on this page. Leave it empty to show {0}.',
  'profile-name-label': 'Name',
  'profile-name-edit': 'Edit name',
  'instance-new-name-hint':
    'Optional, 1 to 64 characters. Left empty, it is shown by its engine and port.',
  'instance-gone':
    'This instance does not exist: it may have been removed elsewhere.',
  'instance-unnamed': 'Unnamed instance',
  'instance-name-save': 'Save',
  'instance-label-cancel': 'Cancel',
  'instance-name-saving': 'Saving the display name…',
  'instance-name-saved': 'Display name saved: {0}.',
  'instance-name-cleared': 'Display name removed: shown as {0}.',
  'api-instance-bad-label':
    'A display name has 1 to 64 characters and no control character; leave it empty to remove it.',
  'api-instance-label-taken':
    'Another instance already shows the display name {0}; pick another one.',
  // Brief 28 ruling 2: the h1 of an instance whose name is not read.
  'instance-heading': 'Instance',
  // Brief 24, A1.4 D1: the 17c start refusal, in words of its own.
  'api-instance-no-model-profiles':
    '{0} has no model profile to serve: assign one on its page first.',
  'write-timeout':
    'Not confirmed: the manager did not answer in time, so this may or may not have been done. The page shows what the manager holds once it answers.',
  loading: 'Loading…',
  'not-found': 'There is no page at this address.',
  'not-found-home': 'Go to the overview',
  'session-sign-in': 'Sign in',
  'session-sign-out': 'Sign out',
  'session-signed-in-as': 'Signed in as {0}',
  'signin-title': 'Sign in',
  'signin-intro':
    'Use the user name and password of your account on the computer that runs Private AI Framework. Only members of its pai group can sign in.',
  'signin-required': 'Sign in to see this page.',
  'signin-session-ended': 'Your session has ended. Sign in again to continue.',
  'signin-username': 'User name',
  'signin-password': 'Password',
  'signin-submit': 'Sign in',
  'signin-busy': 'Signing in…',
  'signin-cancel': 'Cancel',
  'signin-empty-username': 'Enter your user name.',
  'signin-empty-password': 'Enter your password.',
  'signin-failed':
    'Signing in failed. Try again; if it keeps failing, the web service may not be running.',
  'signin-insecure':
    'This connection is not encrypted, so your password is sent over the network as plain text. To keep it private, sign in on the computer that runs Private AI Framework, or only over a network you trust.',
  'api-session-bad-credentials': 'The user name or password is not correct.',
  'api-session-too-many-attempts':
    'Too many attempts. Try again in {0} seconds.',
  'api-session-unavailable':
    'Signing in is not available on this server right now.',
  'api-session-not-administrator':
    'Only members of the pai group can sign in, and this account is not one. Ask whoever administers this computer to add it.',
  'session-revoked':
    'You have been signed out: this account is no longer a member of the pai group. Ask whoever administers this computer to add it again.',
  'overview-title': 'Overview',
  'instance-engine': '{0} instance',
  'instance-state': 'State: {0}',
  'server-title': 'Server',
  // Brief 16 slice 17a: the Server form moves from the instance page to a
  // server profile's page, and its intro names the profile's file; the key is
  // new and `server-intro` is gone with the same slice (17a.12).
  'server-loading': 'Loading the server settings…',
  'server-load-failed': 'The server settings could not be read.',
  // Brief 16 slice 17a: the server profiles list and a profile's page.
  // Brief 26, slice IP6a (26.1): the Profiles group gains the instance
  // profiles entry, first, because an instance profile composes the other two.
  'nav-instance-profiles': 'Instance profiles',
  'nav-server-profiles': 'Server profiles',
  'server-profiles-title': 'Server profiles',
  // Brief 26, 26.16: the port belongs to the instance, so the intro says no
  // more about it, and what uses a server profile is an instance profile.
  'server-profiles-intro':
    'Each server profile holds the llama-server settings an instance profile runs with: its devices, its tags and the rest. Several instance profiles may use the same one.',
  'server-profiles-loading': 'Loading the server profiles…',
  'server-profiles-failed': 'The server profiles could not be read.',
  // Brief 24 (24 A9.1): the empty texts name their next step.
  'server-profiles-empty':
    'There are no server profiles yet: add one with the + below.',
  'server-profiles-column-name': 'Server profile',
  'server-profiles-column-tags': 'Tags',
  'server-profiles-column-used-by': 'Used by',
  // 26.16: a server profile is used by instance profiles, not by instances.
  'server-profiles-unused': 'No instance profile',
  // Brief 22, the 22D4 composition amendment (22 D4.23): the last column of
  // both profile lists, whose header is visually hidden and whose one cell
  // holds the row's trash can. The key is shared by the two lists.
  'profiles-column-actions': 'Actions',
  // Brief 22 slice 22D4 (22 D4.1, D4.2, D4.4, D4.6): the − in the Used by cell
  // of each row of the Server profiles list, its reason when it cannot act, the
  // question of its confirm row, and the line the region says when it is done.
  'server-profiles-delete-row': 'Delete server profile {0}',
  // 26.16: an instance profile names the server profile, so the reason names
  // the instance profile that stands in the way.
  'server-profiles-delete-in-use':
    'An instance profile uses it: give that instance profile another server profile to delete this one.',
  'server-profiles-delete-question':
    'Delete the server profile {0}? Its settings file is removed. This cannot be undone.',
  'server-profiles-deleted': 'The server profile {0} was deleted.',
  'server-profile-back': 'All server profiles',
  // Brief 26, slice IP6a (fe/briefs/26-instance-profiles.md, 26.2 to 26.4): the
  // instance profile list, its row's trash can, and its create form. The words
  // are the brief's; the three it does not quote (`api-instance-profile-name-
  // taken`, `api-invalid-instance-profile-id`, and the done line) follow the
  // server list's siblings. `1a strings` in App.test.tsx pins these against
  // strings/en_US.json, so the production sheet gains exactly IP6a's keys.
  'instance-profiles-title': 'Instance profiles',
  'instance-profiles-intro':
    'An instance profile is one server profile and the model profiles it serves, with where each model runs on this machine. Every instance runs one instance profile; several instances may run the same one.',
  'instance-profiles-loading': 'Loading the instance profiles…',
  'instance-profiles-failed': 'The instance profiles could not be read.',
  'instance-profiles-empty':
    'There are no instance profiles yet: add one with the + below.',
  'instance-profiles-column-name': 'Instance profile',
  'instance-profiles-column-server': 'Server profile',
  'instance-profiles-column-models': 'Configurations',
  'instance-profiles-column-used-by': 'Used by',
  'instance-profiles-configurations-count': '{0} configurations',
  'instance-profiles-configurations-count-one': '1 configuration',
  'instance-profiles-models-none': 'None',
  'instance-profiles-unused': 'No instance',
  'instance-profiles-delete-row': 'Delete instance profile {0}',
  'instance-profiles-delete-in-use':
    'An instance uses it: give that instance another instance profile to delete this one.',
  'instance-profiles-delete-question':
    'Delete the instance profile {0}? Its model entries and their placement settings are removed; the server and model profiles stay. This cannot be undone.',
  'instance-profiles-deleted': 'The instance profile {0} was deleted.',
  'api-instance-profile-in-use':
    'An instance uses the instance profile {0}: give it another one first.',
  'instance-profiles-new': 'New instance profile',
  'instance-profiles-new-title': 'New instance profile',
  'instance-profile-name': 'Name',
  'instance-profile-name-hint': '1 to 64 characters, without ; or #.',
  'instance-profile-server-choose': 'Choose a server profile',
  'instance-profile-no-server': 'Create a server profile first.',
  'api-instance-profile-name-taken':
    'The instance profile {0} is already there.',
  'api-invalid-instance-profile-id':
    "{0} cannot be an instance profile name: use letters, digits, '.', '_' and '-', starting with a letter or a digit.",
  // Brief 26 slice IP6b (26.6, 26.7, 26.8, the brief's item 15): the sections
  // of one instance profile's page. Every English here is the brief's own
  // sentence, so `1a strings` in App.test.tsx pins it against
  // strings/en_US.json. The keys the brief names with no words of its own
  // (`instance-profile-server-switching`, `instance-profile-model-removed`) and
  // the refusal reasons of 26.6 and 26.8: the IP6b review's R11 writes the
  // sentences of `no-server-profile-named`, `no-instance-profile-named` and
  // `no-instance-profile-model` in brief 26 section 3, so their English is the
  // brief's and `1a strings` pins it. (`instance-profile-model-listed` is
  // retired by brief 88's 88.11: it is no key of this harness any more.)
  // `no-model-profile-named` stays out: the brief keeps the key and the text the
  // strings file had before IP6b, so the file is its source.
  'instance-profile-server-title': 'Server profile',
  // Brief 90c (90.20): the select's label and the button's words change; the
  // link to the profile in use is new (`instance-profile-server-open`).
  'instance-profile-server-switch-label': 'Server profile in use',
  'instance-profile-server-switch': 'Switch server profile',
  'instance-profile-server-open': 'Open this server profile',
  'instance-profile-server-switch-hint':
    "Every instance running this instance profile uses it from its next start. The models' devices are checked against its devices.",
  'instance-profile-server-switching': 'Switching the server profile…',
  'instance-profile-server-switched':
    'This instance profile now uses the server profile {0}.',
  // R9 (26.6): the device rule of this page names the model, the key and the
  // device, not an instance, so its own key says the chosen server profile.
  'api-instance-profile-device-outside':
    "Model profile {0} sets {1} = {2}, a GPU outside the Devices of the chosen server profile. Change that setting on the model's entry, or choose another server profile.",
  'api-no-instance-profile-model':
    'This instance profile no longer lists {0}: it was removed elsewhere.',
  // Brief 26 slice IP6f (26.13, 26.14, and the brief's item 12): the instance
  // page's instance profile section, and its address section. The two sentences
  // the brief names with no words of its own are `instance-profile-switched`,
  // which keeps the shape of 17d's `instance-server-switched` it replaces, and
  // the port check's `field-error-port`, whose range is 26.14's own (1 to
  // 65535). `api-invalid-hostname` is the GUI's `client-unresolvable-host`
  // (crates/core/strings/en_US.toml), as every `api-` key copies it.
  'instance-profile-title': 'Instance profile',
  'instance-profile-switch-label': 'Profile in use',
  'instance-profile-switch': 'Switch profile',
  'instance-profile-open': 'Open this instance profile',
  'instance-profile-switch-choose': 'Choose an instance profile',
  'instance-profile-switch-hint':
    'The instance reads its instance profile when it starts.',
  'instance-profile-switched':
    'This instance now uses the instance profile {0}.',
  'instance-profile-switched-restart':
    'This instance now uses the instance profile {0}: restart it to apply.',
  'instance-address-title': 'Address',
  // Brief 24 (24 A4.1, A4.2): the address line of the instance page's header.
  'instance-address-copy': 'Copy address',
  'instance-address-copied': 'Copied.',
  'instance-address-copy-failed': 'Not copied: select the address and copy it.',
  'instance-address-local': 'Reachable only from the server machine itself.',
  'instance-address-port': 'Port',
  'instance-address-save': 'Save address',
  // Brief 30 section 1 (NC N1): the notices of an instance whose settings did
  // not apply, and the save that answers unfit (N2 uses the last two).
  'unfit-tile': 'Latest settings not applied',
  'unfit-instance': 'The latest settings of this instance are not applied. {0}',
  'unfit-row': '{0}: its latest settings are not applied. {1}',
  'unfit-other': 'The reason is {0}.',
  'save-saved-unfit': 'Saved, but not applied to this instance.',
  'unfit-bar': 'Not applied to: {0}.',
  'unfit-profile-link': 'Open its instance profile',
  // Brief 44 (DW6): the refusal `api-models-dir-not-writable` that the save pages
  // still show. Its sentence fills `{0}` with the model profile, `{1}` with the
  // instance, `{2}` with the folder and `{3}` with the account.
  'api-models-dir-not-writable':
    'Instance {1} cannot download model profile {0}: its account {3} cannot write to the folder {2}. Give {3} write access to {2} on the server machine.',
  'field-error-port': 'Enter a whole number from 1 to 65535.',
  'api-invalid-hostname': 'The host name {0} does not resolve to an address.',
  'api-address-in-use':
    'The instance {0} already listens on this address and port. Pick another port.',
  'api-engine-ports-invalid':
    'EnginePorts in the [Node] section of manager.ini reads "{0}", which is not a port range, so the node cannot pick a port for a new instance. Write two ports from 1024 to 65535 joined by a dash, such as 23620-23699.',
  // Brief 36 (NS3.9): the refusals of the Settings read.
  'api-node-listen-invalid':
    '{0} is not an address this service can listen on. Write an IP address and a port from 1024 to 65535, such as 0.0.0.0:23601.',
  'api-node-file-unreadable':
    'The manager could not read {0}, so the value in use is not known.',
  // Brief 36 (NS3b.5): a refused models folder.
  'api-node-models-dir-refused':
    'ModelsDir in the [Node] section of manager.ini reads "{0}", which is not an absolute path or contains a semicolon or a number sign (#), so the default models folder applies. Write an absolute path without either.',
  'api-no-free-port':
    "Every port from {0} to {1}, the node's engine range, is taken. Remove an instance you no longer need, or widen EnginePorts in the [Node] section of manager.ini, then create again.",
  'api-bff-port-in-use':
    'The web UI listens on this port (Listen in the [Bff] section of bff.ini), and nothing else may share it on any address. Pick another port.',
  'api-gateway-port-in-use':
    'The gateway listens on this port (Listen in the [Gateway] section of gateway.ini), and nothing else may share it on any address. Pick another port.',
  // 85a (fe/briefs/85-duplicate-entry.md, 85.1 and 85.2): the words that say
  // where each setting lives.
  'instance-profile-models-title': 'Configurations',
  'instance-profile-models-intro':
    'The configurations every instance running this profile serves, in this order. A configuration is a model with its own context, GPUs, layers, batch and cache here: open one to set them, or use Add another configuration to serve the same model again with other settings.',
  'instance-profile-models-column-name': 'Configuration',
  'instance-profile-models-column-model': 'Model',
  'instance-profile-model-inline': 'Model: {0}',
  'instance-profile-models-column-placement': 'Placement',
  'instance-profile-models-column-enabled': 'Enabled',
  'instance-profile-model-enabled-switch': 'Serve {0}',
  'instance-profile-model-enabled-on': 'On',
  'instance-profile-model-enabled-off': 'Off',
  'instance-profile-model-enabling': 'Enabling {0}…',
  'instance-profile-model-disabling': 'Disabling {0}…',
  'instance-profile-model-enabled-done': '{0} is enabled.',
  'instance-profile-model-disabled-done': '{0} is disabled.',
  'api-instance-profile-model-several':
    'More than one configuration of this instance profile has that name, so the switch cannot tell which one to write. Rename one of them first.',
  'instance-profile-entry-enabled-label': 'Enabled',
  'instance-profile-model-enabled-hint':
    'A disabled configuration is not served: llama-server does not load it and the gateway does not list it. Its settings are kept. A change applies when the instance starts again.',
  'instance-profile-model-disabled-tag': '(disabled)',
  'instance-profile-entry-enabled-note':
    'Written at once, not with Save changes.',
  'instance-profile-models-all-disabled':
    'Every configuration here is disabled: clients see no model from this instance profile.',
  'instance-profile-placement-default': "llama.cpp's defaults",
  'instance-profile-placement-count': '{0} settings',
  'instance-profile-placement-count-one': '1 setting',
  // Brief 86 (86b, 86.8): the Placement cell's parts, the context, the GPUs and the count.
  'instance-profile-placement-ctx': 'ctx {0}',
  'instance-profile-placement-more': '{0} more',
  'instance-profile-placement-more-one': '1 more',
  // Brief 105 (fe/briefs/105-strata-follow-ups.md, 105.1 to 105.14): the new texts, as the brief gives them.
  'instance-profile-placement-default-strata': "Strata's choice",
  'instance-profile-placement-gpu': 'GPU {0}',
  'instance-profile-models-source-defaults-strata': "Strata's defaults",
  // Brief 112 (SA112.14): replaces `api-model-profile-file-shared-with`.
  'api-model-profile-file-shared-by':
    'Nothing was removed. {0} is also used by these model profiles:',
  // Brief 113 (RA113.8, RA113.1, RA113.2).
  'api-model-profile-file-shared-next':
    'Its box is now unavailable: delete again without it.',
  'delete-file-in-use-many': 'In use by the model profiles below: kept.',
  'prepare-copy-kept-many':
    'The llama.cpp copy stays: the model profiles below use it.',
  'instance-profile-models-empty':
    'This instance profile serves no model yet. An instance running it cannot start until it serves one.',
  'instance-profile-models-add': 'Add a model profile',
  'instance-profile-models-add-title': 'Add a model profile',
  'instance-profile-models-add-label': 'Model profile',
  'instance-profile-models-add-choose': 'Choose a model profile',
  'instance-profile-models-add-button': 'Add',
  'instance-profile-models-add-none':
    'There is no model profile to add. Create one on the Model profiles page.',
  // 88a (88.2 to 88.4): the name a Shadow is served under, asked by the add.
  'instance-profile-shadow-name': 'Name clients select',
  'instance-profile-shadow-name-hint':
    "Clients ask for the model by this name. Letters, digits, '.', '-' and '_'. You can change it later on the configuration's page.",
  'instance-profile-shadow-name-taken':
    'This instance profile already serves a model as {0} (names are compared without letter case). Pick another name.',
  'instance-profile-shadow-adding': 'Adding…',
  'instance-profile-shadow-add-unknown':
    'The manager did not answer in time, so the configuration may or may not have been added. Read the list below.',
  // 88b (88.12 to 88.14): the copy button and the form of Add another Shadow.
  'instance-profile-shadow-another-row': 'Add another configuration of {0}',
  'instance-profile-shadow-another-title': 'Add another configuration of {0}',
  'instance-profile-shadow-another-note':
    '{1} keeps its own settings. The new configuration starts with its context, GPUs, layers, batch and cache and serves the same model profile, so a change to {0} reaches both.',
  'instance-profile-shadow-another-button': 'Add configuration',
  'instance-profile-model-added':
    "{0} added. It runs with llama.cpp's defaults until you set its placement.",
  'instance-profile-models-remove-row': 'Remove {0} from this instance profile',
  'instance-profile-models-remove-question':
    'Remove {0} from this instance profile? Its settings here are removed and clients can no longer select it by that name. The model profile stays.',
  'instance-profile-models-remove': 'Remove',
  // R10 (26.8): a remove is not a delete, so the confirm's status while the
  // DELETE runs is this, not `confirm-deleting` ("Deleting…").
  'instance-profile-model-removing': 'Removing…',
  'instance-profile-model-removed': '{0} removed.',
  // 81 (S17e): the add form's Start from fieldset and its copy picker
  // (fe/briefs/81-model-entry-start-from.md, section 3).
  'instance-profile-models-source-defaults': "llama.cpp's defaults",
  'instance-profile-models-source-copy': "Another entry's settings",
  'instance-profile-models-copy-from': 'Configuration to copy',
  // 85a (85.2): what the copy choice copies, and what stays shared.
  'instance-profile-models-copy-hint':
    "Its context, GPUs, layers, batch and cache are copied. The model profile's own settings are shared, not copied.",
  'instance-profile-models-copy-choose': 'Choose a model entry',
  'instance-profile-model-added-copied': '{0} added from {1}.',
  // 26.9 and 26.10: the model entry page. Every English is the brief's section 4
  // word; `1a strings` in App.test.tsx pins these against strings/en_US.json.
  'instance-profile-entry-back': 'Instance profile {0}',
  'instance-profile-entry-summary':
    'A configuration of {0} in the instance profile {1}, on the server profile {2}.',
  // Brief 91 (91.1, 91.3): the name of a configuration is a field under the
  // summary, with its hint and, while a valid new name is typed, its warning.
  // `instance-profile-entry-name-locked` is retired by 91 and leaves this mirror.
  'instance-profile-entry-name-hint':
    "Clients ask for this configuration by this name. Letters, digits, '.', '-' and '_'; no other configuration of this instance profile may have the same name, whatever the letter case.",
  'instance-profile-entry-name-warning':
    'Clients that ask for {0} must be changed to {1}.',
  // Brief 110 (RR110.2, RR110.5, RR110.6): a rename of a configuration an
  // active instance serves asks once, saves and restarts.
  'instance-profile-entry-rename-question':
    'Save the name {0} and restart {1} now?',
  'instance-profile-entry-rename-effects':
    'Until the restart, the gateway cannot reach this configuration by either name. The restart cuts the requests in progress and loads the models again.',
  'instance-profile-entry-rename-confirm': 'Save and restart',
  'instance-profile-entry-renamed': 'Saved as {0}.',
  'instance-profile-entry-rename-not-restarted':
    'Saved as {0}; {1} did not restart, so the gateway cannot reach it yet.',
  // 85a (85.3): the paragraph that replaces the model profile link.
  'instance-profile-entry-split':
    "This page sets this configuration's context, GPUs, layers, batch and cache. Its file, sampling, chat template and speculation are in the model profile {0}, shared by every configuration of it.",
  'instance-profile-entry-duplicate-hint':
    'To serve this model again here with other hardware settings, use Add another configuration in the list of {0}.',
  'instance-profile-entry-missing': '{0} is not in the instance profile {1}.',
  'instance-profile-entry-devices-of': 'The devices of the server profile {0}.',
  // Brief 67 (DV2, B3): the GPUs fieldset's default line and outside notes.
  'instance-profile-entry-gpu-default-set':
    "No GPU checked: this model uses the server profile's GPUs, {0}.",
  'instance-profile-entry-gpu-default-all':
    'No GPU checked: llama.cpp uses every GPU it finds on this node.',
  'instance-profile-entry-gpu-default-cpu':
    'The server profile runs on the CPU only, so this model does too.',
  'instance-profile-entry-gpu-outside': "(not among the server profile's GPUs)",
  // Brief 67 (DV2b, C3): the two notes say what runs, not what to refuse.
  'instance-profile-entry-gpu-outside-note':
    "{0}: not among the server profile's GPUs, so this model runs on {1}, whatever is checked here. Uncheck {0} so this list matches what runs.",
  'instance-profile-entry-gpu-outside-note-cpu':
    'The server profile runs on the CPU only, so this model does too, whatever is checked here. Uncheck {0} so this list matches what runs.',
  // Brief 28 (V2b.2, V2b.3, V2b.5): the keys the names tests read, as en_US.json has them.
  'instance-profile-back': 'All instance profiles',
  // Brief 87 (87c): the GPU card's intro links to the Common card, and its
  // one-line summary of the shares.
  'instance-profile-entry-gpu-intro':
    'How this model is split across the GPUs. Which GPUs, and how much each holds, are set in {0}.',
  'instance-profile-entry-gpu-intro-link': 'Common',
  'instance-profile-entry-gpu-summary': 'Now: {0}',
  // Brief 86 (86d): the Common card of the entry page, first on the page.
  'instance-profile-entry-common-card': 'Common',
  'instance-profile-entry-common-intro':
    'What is changed most often for one entry: its context, parallel requests, batch sizes, cache types and GPUs. Everything else is in the cards below.',
  // Brief 86e (86.29 to 86.31): the copy control of the entry page.
  'instance-profile-entry-copy-open': 'Copy settings from another entry',
  'instance-profile-entry-copy-from': 'Copy from',
  'instance-profile-entry-copy-note':
    "Replaces this entry's context, GPUs, layers, batch and cache in the form with those of the entry you choose, and clears the ones it does not set. Nothing is saved until you press Save changes.",
  'instance-profile-entry-copy-dirty':
    'Your unsaved edits on this page are replaced too.',
  'instance-profile-entry-copy-button': 'Replace settings',
  'instance-profile-entry-copy-reading': 'Reading {0}…',
  'instance-profile-entry-copy-done':
    'Settings of {0} are in the form. Save changes to keep them, or Discard to go back.',
  // The refusal reasons of 26.8 whose sentence section 3 does not give stay out
  // of this mirror: their words are the coder's to write, and
  // InstanceProfiles2.test.tsx reads them from strings/en_US.json with `words`
  // and fails on a key that is not there.
  // 22 D4.12: the page's status row and its two sentences leave with 22 D4.9
  // (`server-profile-unused` and `server-profile-used-by` are gone); the list's
  // Used by cell keeps `server-profiles-unused` and gains the row's −.
  'instance-server-none': 'None',
  // Brief 16 slice 17e: the instance page's Model profiles section. Every English
  // is the brief's section 2 table; `1a strings` in App.test.tsx pins these
  // against strings/en_US.json, so the sheet gains exactly 17e.11.
  'instance-models-loading': 'Loading the model profiles…',
  // 16 17e.14 (the 17e amendment of 2026-11-25): the group label is the short
  // word, which fits the field's label column on one line.
  // Brief 16 slice 17b: the create form on the pool list, and the delete of a
  // profile no instance runs on its page. `1a strings` in App.test.tsx pins
  // these against strings/en_US.json, so the sheet gains exactly 17b.10.
  'server-profiles-new': 'New server profile',
  'server-profiles-new-title': 'New server profile',
  'server-profile-name': 'Name',
  'server-profile-name-hint': '1 to 64 characters, without ; or #.',
  'create-button': 'Create',
  'create-cancel': 'Cancel',
  'create-creating': 'Creating…',
  'field-error-required': 'Enter a value.',
  'api-profile-bad-name':
    'A name has 1 to 64 characters and no control character.',
  'api-profile-name-taken':
    'There is already a profile named {0} (names are compared without letter case). Pick another name.',
  'create-unknown':
    'The manager did not answer in time, so it may or may not have been created. The list shows it if it was.',
  'server-profile-delete': 'Delete server profile',
  'server-profile-delete-question':
    'Delete the server profile {0}? Its settings file is removed, with any unsaved changes on this page. This cannot be undone.',
  'confirm-delete': 'Delete',
  'confirm-cancel': 'Cancel',
  'confirm-deleting': 'Deleting…',
  'server-profile-deleted': 'The server profile {0} was deleted.',
  'api-client-server-profile-exists':
    'The server profile {0} is already there.',
  'api-client-server-profile-in-use':
    'The server profile {0} is already used by instance {1}.',
  'api-client-no-server-profile': 'There is no server profile of that name.',
  'api-server-profile-bad-id':
    "invalid server profile id `{0}`: use lowercase letters, digits and '-', starting with a letter or digit, up to 32 characters",
  'api-unknown-engine': 'The engine {0} is not installed on this node.',
  // Brief 16 slice 17c (as its 17c check of 2026-11-25 amends it): the create
  // form of the Overview, and the Remove of the instance page. `1a strings` in
  // App.test.tsx pins these against strings/en_US.json, so the sheet gains
  // exactly 17c.12. The ID field's hint is `instance-new-id-hint`: 17c.1 names
  // it `instance-name-hint`, a key 17f2.10 took for the display name's hint, so
  // the create form's hint needs a key of its own.
  'instances-new': 'New instance',
  'instances-new-title': 'New instance',
  'instance-new-loading': 'Loading the instance profiles…',
  // Brief 26, 26.15: the create form chooses an instance profile, and every
  // one is listed, so no "free" rule.
  'instance-new-instance-profile': 'Instance profile',
  'instance-new-instance-profile-hint':
    'The instance profile it runs: its server profile and its models. Several instances may run the same one.',
  'instance-new-instance-profile-choose': 'Choose an instance profile',
  'instance-new-profiles-link': 'Instance profiles',
  'instance-new-no-instance-profile': 'Create an instance profile first.',
  'instance-new-note':
    "The new instance gets the first free port of the node's engine range, which its page can change. It does not start at boot until you set it there.",
  'instance-remove': 'Remove instance',
  'instance-remove-stop-first': 'To remove this instance, stop it first.',
  'instance-remove-question':
    'Remove the instance {0}? Its service, name, address and instance tags are removed; its instance profile stays in the list of instance profiles. This cannot be undone.',
  'confirm-remove': 'Remove',
  'confirm-removing': 'Removing…',
  'instance-removed': 'The instance {0} was removed.',
  'api-instance-running':
    'the instance `{0}` is running: stop it before removing it',
  // Brief 16 slice 17d (as its 17d check of 2026-11-26 amends it): the restart
  // offer of a save and of a switch, and the instance page's server profile
  // switch. `1a strings` in App.test.tsx pins these against
  // strings/en_US.json, so the sheet gains exactly 17d.11's keys.
  'restart-offer-button': 'Restart {0}',
  'restart-offer-running': 'Restarting {0}…',
  'restart-offer-sent':
    '{0} is restarting: its page shows when it is running again.',
  'save-saved-restart-ids': 'Saved: restart {0} to apply.',
  'api-client-not-authorized':
    'Not authorized: the system refused this request.',
  'api-client-unavailable':
    'The Private AI manager service is not running or not reachable.',
  'field-default': 'default',
  'field-auto': 'auto',
  'field-no-key': 'No key',
  'field-about': 'About',
  'field-show': 'Show',
  'field-changed': 'Changed, not saved.',
  'card-changed': '{0} changed',
  'option-default': 'default',
  'option-on': 'on',
  'option-off': 'off',
  'option-internal': 'internal',
  'option-none': 'none',
  'server-network': 'Network',
  'server-resources': 'Resources',
  'server-moe-direct-io': 'MoE cache direct I/O',
  'server-moe-direct-io-hint':
    'Chooses how llama.cpp reads the MoE experts that stay in the model file when the MoE cache is on. Direct I/O reads them from disk without filling the page cache; the alternative is memory mapping.\n' +
    'It only matters for MoE models with a MoE cache above 0 (set per model profile) whose experts are not loaded in memory.\n' +
    "default = don't set the variable: llama.cpp chooses, and uses direct I/O when those experts are larger than about 1.2 times the available memory.\n" +
    'on = always direct I/O. It helps only on a filesystem that supports direct reads; on one that does not (ntfs3 was measured), llama.cpp falls back to memory mapping and writes that in the log.\n' +
    'off = never direct I/O.\n' +
    'Applies to every instance that uses this server profile, at its next restart.\n' +
    'Variable: LLAMA_MOE_CACHE_DIRECT_IO',
  // Brief 27, slice R5 (section 2): the GPUs of a server profile.
  'server-devices': 'GPUs',
  'server-devices-hint':
    "The GPUs that instances running this server profile may use. A model's entry can check some of them; a model that checks none uses all of these, in this order.",
  'server-devices-all': 'Every GPU of this node',
  'server-devices-some': 'Only these GPUs',
  'server-devices-none': 'No GPU (CPU only)',
  'server-devices-row': '{0}: {1}, {2} MiB',
  'server-devices-row-missing': "{0}: not found by this node's GPU probe",
  'server-devices-loading':
    "Reading this node's GPUs… The first read can take half a minute.",
  'server-devices-failed':
    "The node's GPU list could not be read, so no GPU can be checked now. Every GPU and No GPU still work.",
  'field-error-devices-pick':
    'Check at least one GPU, or choose another option.',
  'server-advanced': 'Advanced',
  'server-snapshots': 'Conversation snapshots',
  'server-sdk': 'SDK tuning',
  'server-sdk-intro':
    "Settings of the GPU vendor's own libraries, passed to llama-server as environment variables at launch. They are not llama.cpp flags: nothing checks their values, and each one only affects its own backend.",
  'server-cuda-and-rocm': 'CUDA and ROCm',
  'server-base-url': 'Base URL',
  'server-base-url-hint':
    'The address integrations use (opencode.json and Claude Code).\nDefault: built from host and port, with /v1 added for opencode.json; the default shown is that of the saved settings. Untick default to enter your own, for a proxy or gateway.',
  'server-api-key': 'API key',
  'server-cpu-threads': 'CPU threads',
  'server-cpu-threads-hint':
    "How many CPU threads generate tokens. More won't help once the GPU is the limit.\ndefault = the physical core count (llama.cpp's own); on Linux with a hybrid Intel CPU, the performance cores only. Maximum = the logical processors of the computer running the server.\nFlag: --threads",
  'server-batch-threads': 'Batch threads',
  'server-batch-threads-hint':
    'How many CPU threads read the prompt (prefill).\nDefault: the same as CPU threads. Maximum = the logical processors of the computer running the server.\nFlag: --threads-batch',
  'server-max-models': 'Max models',
  'server-memory-margin': 'Memory margin',
  'server-web-ui': 'Web UI',
  'server-web-ui-hint':
    "Serves the built-in chat page at /. With it off, the API keeps working.\nDefault: on (llama.cpp's own).\nFlag: --no-ui",
  'server-web-ui-toggle': 'serve the built-in chat UI',
  'server-mcp-proxy': 'Web UI MCP proxy',
  'server-mcp-proxy-toggle': "serve the web UI's MCP proxy endpoint",
  'server-log-level': 'Log level',
  'server-log-level-hint':
    "How much llama-server writes to its log. Each level includes the ones below it: OUTPUT:0 writes almost nothing, DEBUG:5 everything.\ndefault = TRACE:4, the framework's (llama.cpp's own is INFO:3); it records each request in the instance's log. DEBUG:5 also logs the per-tensor lines tools\\report-memory.ps1 reads.\nFlag: --log-verbosity",
  'server-save-on-shutdown': 'Save on shutdown',
  'server-save-on-shutdown-toggle':
    'snapshot the KV cache on stop and restore it on start',
  'server-snapshot-folder': 'Snapshot folder',
  'server-profiler-attach': 'Profiler attach',
  'server-profiler-attach-toggle': 'allow rocprofv3 --attach',
  // Brief 25 slice GT2.2: the ROCm subgroup's Host memory as GTT checkbox.
  'server-rocm-gtt': 'Host memory as GTT',
  'server-rocm-gtt-toggle': "keep ROCm's host memory in GTT",
  'server-rocm-gtt-hint':
    "Puts the memory ROCm takes from system RAM in the graphics driver's GTT pool, so the kernel no longer moves it while llama-server runs. Without this, memory compaction and reclaim can stall the GPU in the middle of a request.\nTurn it off if loading a model fails after this was switched on: GTT memory cannot be swapped out, and GTT is capped near half the RAM, so a large allocation in system memory can fail where it used to succeed.\nChecked = set both variables to 0 (the default); unchecked = don't set them, so ROCm's own defaults apply.\nNo effect on CUDA, Vulkan or Metal builds.\nVariables: HSA_USERPTR_FOR_PAGED_MEM=0, HSA_SVM_FOR_PAGED_MEM=0",
  'server-allreduce': 'Tensor-split AllReduce',
  // Brief 47: the Bootstrap interface field under the AllReduce select.
  'server-nccl-ifname': 'Bootstrap interface',
  'server-nccl-ifname-hint':
    'The network interface the collective library (RCCL, or NCCL on CUDA) uses to connect the GPUs when the instance starts.\nOn one node every GPU runs in one process, so lo, the loopback interface, always works, even at boot before the network card has an address. A network card with no address yet makes the library fail, and the engine falls back to the internal AllReduce without a warning.\nKeep lo unless you have a reason to choose another interface.\nVariable: NCCL_SOCKET_IFNAME',
  // Brief 72: the Bootstrap interface is a radio list of the node's interfaces.
  'server-nccl-ifname-loopback':
    'loopback, the default: always works on one node, even at boot',
  'server-nccl-ifname-missing':
    'not on this machine now: the library cannot connect on it, and the engine falls back to the internal AllReduce',
  'field-error-nccl-ifname':
    'This is not one interface name, so it cannot be saved. Choose an interface from the list.',
  'api-nccl-ifname-bad':
    '{0} is not one interface name. Choose an interface from the list.',
  'server-gpu-graphs': 'Disable GPU graphs',
  'server-gpu-graphs-toggle': 'launch kernels one by one',
  'server-kv-rotation': 'KV rotation',
  'server-kv-rotation-toggle': 'disable the KV-cache rotation',
  // Keys that stay as they are.
  'version-label': 'Version {0}',
  'version-unavailable': 'The version could not be read from the service.',
  'instances-title': 'Instances',
  // Brief 17, U17a.1: the Overview has a loading text of its own, its status
  // while GET /api/instances is pending.
  'instances-loading': 'Loading the instances…',
  'instances-empty': 'No instances are configured: add one with the + below.',
  // Brief 24 (24 A7.1, A9.2).
  'instance-back': 'Overview',
  'read-again': 'Read again',
  // Brief 63 (decision 6, section 2): the stale-state line of the polled pages,
  // `{0}` the `time` element of the last good answer.
  'stale-state':
    'Could not read the state since {0}: what this page shows may be out of date.',
  'name-unread': 'Name not read',
  'names-failed':
    'Some names could not be read. Profiles with no name shown cannot be renamed or deleted now.',
  // Brief 28, V2d leftovers (new keys, not yet in en_US.json): the status while Read again
  // reads the names, and the instance profile page's failed read (one profile, not the pool).
  'names-reading': 'Reading the names…',
  'instance-profile-failed': 'The instance profile could not be read.',
  // Brief 28, V2b (section 2): the headings and the gone texts of the profile pages.
  'server-profile-heading': 'Server profile',
  'instance-profile-heading': 'Instance profile',
  'model-profile-heading': 'Model profile',
  'instance-profile-entry-heading': 'Configuration',
  'server-profile-gone':
    'This server profile does not exist: it may have been deleted elsewhere.',
  'instance-profile-gone':
    'This instance profile does not exist: it may have been deleted elsewhere.',
  'model-profile-gone':
    'This model profile does not exist: it may have been deleted elsewhere.',
  'api-model-profile-name-key':
    "{0} is the profile's name: change it with the pencil beside the name, not as a setting.",
  'api-no-server-profile-named': 'The server profile was deleted elsewhere.',
  'api-no-instance-profile-named':
    'The instance profile was deleted elsewhere.',
  'api-no-model-profile-named':
    'The model profile was deleted elsewhere. Open the list of all model profiles again to see them as they are.',
  'server-profile-intro':
    'llama-server settings of the instance that runs this server profile, shared by every model it serves. Per-model settings belong to the model profiles.',
  'server-profile-intro-strata':
    "Settings of the Strata instance that runs this server profile, applied to every instance that uses it. The model's own settings belong to the model profile and the configuration.",
  'instances-failed': 'The instances could not be read.',
  'instances-manager-unavailable':
    'The manager is not running or does not answer.',
  'instances-not-authorized': "The manager refused the web service's request.",
  'instance-state-active': 'Running',
  'instance-state-inactive': 'Stopped',
  'instance-state-activating': 'Starting',
  'instance-state-deactivating': 'Stopping',
  'instance-state-failed': 'Failed',
  'instance-state-other': 'Unknown ({0})',
  // Slice 1b (section 5.6): editing and saving.
  'save-button': 'Save changes',
  // Brief 24 (24 A8.1): the bar's Save names its keyboard shortcut.
  'save-shortcut': 'Shortcut: Ctrl+S',
  'save-discard': 'Discard',
  'save-saving': 'Saving…',
  'save-unsaved': 'You have unsaved changes.',
  'save-saved': 'Saved.',
  'save-saved-restart': 'Saved: restart llama-server to apply.',
  'save-invalid': 'Not saved: correct the marked fields.',
  'save-refused': 'Not saved: {0}',
  // Sub-slice 2h.10 (fe/briefs/02h-model-profile-save.md, criterion 198a): the alert
  // for a refusal on a field that cannot take focus.
  'save-refused-at': 'Not saved: {0}. The field is {1}, on the card {2}.',
  'save-failed':
    'Not saved: the service did not answer as expected. Your changes are kept; try again.',
  'save-reload': 'Reload',
  'session-ended':
    'Your session has ended. Sign in again to save; your changes are kept.',
  'discard-title': 'Discard unsaved changes?',
  'discard-description':
    'You have unsaved edits that will be lost if you continue.',
  'discard-keep': 'Keep editing',
  'discard-confirm': 'Discard changes',
  'field-error-number': 'Enter a whole number from {0} to {1}.',
  'field-error-number-min': 'Enter a whole number of at least {0}.',
  'field-error-whole-number': 'Enter a whole number, without a decimal point.',
  'field-error-gpu-layers': 'Enter a whole number, auto or all.',
  'field-error-decimal':
    'Enter a number, such as 0.7 (a decimal comma also works).',
  'field-error-comment-markers':
    'Remove the ; and # characters: the INI file would cut the value there.',
  'field-error-fit-target':
    'Enter MiB as whole numbers: one number, or one per device separated by commas, such as 2048,1024.',
  'field-error-json-object':
    'Enter one JSON object in braces, such as {"enable_thinking": false}.',
  'api-not-whole-number-in-range':
    '{0} = `{1}` is not a whole number from {2} to {3}',
  'api-comment-markers':
    "{0} contains ';' or '#', which starts a comment in the INI format and cuts the value short; use a value without those characters",
  'api-load-on-startup-over-max':
    '{0} enabled model profiles would load on startup, but the server loads at most {1} models at once (Max models) and would not start. Turn Load on startup off on another one, or raise Max models.',
  'api-load-on-startup-unlimited':
    '{0} enabled model profile(s) would load on startup with Max models = 0, which llama-server rejects at startup (it reads 0 as a limit there, not as unlimited). Set Max models to at least {0}, or turn Load on startup off.',
  // The manager can name the web service itself as the holder of the address,
  // so the sentence names only the holder ({0}).
  'api-client-address-in-use': '{0} already uses that address and port.',
  'api-client-unresolvable-host':
    'The host name {0} does not resolve to an address.',
  // Slice S3 (section 4e): a save of a hand-edited file that binds 0.0.0.0
  // with other addresses. The English is the en_US.toml line, verbatim.
  'api-bind-all-with-others':
    'Hostname lists 0.0.0.0 with other addresses; 0.0.0.0 already covers every address, so bind it alone.',
  'api-server-changed-elsewhere':
    'These settings changed elsewhere, or the web service restarted, after you opened them. Reload to see them; your edits here will be lost.',
  // Brief 41 (19d-F1, section 3): a save that met a change elsewhere reads the
  // page again and keeps the user's edits. The English is the brief's, verbatim.
  // The two texts it replaces (`api-model-profile-changed-elsewhere`,
  // `api-stale-revision-reread`) are gone from the mirror with it.
  'save-rebasing': 'Changed elsewhere: reading it again…',
  'save-rebased': 'Changed elsewhere: read again, your edits kept.',
  'save-rebased-clash':
    'Changed elsewhere: read again, your edits kept. Also changed there: {0}.',
  'save-rebased-clean':
    'These settings changed elsewhere to the values you had set: nothing left to save.',
  'save-rebase-failed':
    'Not saved: these settings changed elsewhere after you opened them, and reading them again failed. Save again to retry, or Reload to drop your edits.',
  'field-changed-elsewhere': 'Changed elsewhere to {0}.',
  'field-changed-elsewhere-unset':
    'Changed elsewhere: removed, so the default applies.',
  'field-use-elsewhere': 'Use this value',
  'field-use-elsewhere-for': 'Use this value for {0}',
  // 66a review D1: the clash line's port and choice words (BC.10: "port N on
  // choice"), the same text as en_US.json (`1a strings`).
  'bind-clash-value': 'port {0} on {1}',
  'api-other': 'The request was refused ({0}).',
  // Sub-slice 2h.2 (fe/briefs/02h-model-profile-save.md, the table of criterion 150):
  // the bff's 422 keys for a model profile. Each English is the en_US.toml line the
  // criterion names, verbatim (no closing full stop, as every copied check).
  'api-not-a-number': '{0} = `{1}` is not a number',
  'api-not-one-of': '{0} = `{1}` is not one of: {2}',
  'api-not-json-object':
    '{0} is not a JSON object (a list of "key": value pairs in braces)',
  'api-min-above-max':
    '{0} = {1} is above {2} = {3}: the minimum cannot exceed the maximum',
  'api-fit-target-format':
    'fit-target `{0}`: {1} as whole numbers, one value or a comma-separated list per device',
  'api-moe-cache-with-tensor-split':
    "MoE cache with GPU split mode tensor: llama.cpp's MoE cache does not support tensor parallelism and the model would not load. Set the MoE cache to 0 or pick another GPU split mode.",
  'api-moe-cache-below-floor':
    'MoE cache {0} MiB is too small: this model needs at least {1} MiB, room for the experts of one token, or llama.cpp would not load it. Raise the MoE cache, or set it to 0 for no cache.',
  'api-model-profile-no-model':
    '`{0}` names no model file: every model profile needs a `model` path',
  'api-override-no-pattern': 'tensor override {0} has an empty pattern',
  'api-override-no-device':
    'tensor override {0} (`{1}`) names no device: a rule is `<pattern>=<device>`, and llama.cpp splits it at the first `=`',
  // Brief 21, TP2 (fe/briefs/21-tensor-placement.md, section 2): the two
  // refusals the manager added for `override-tensor`. The English is
  // crates/core/strings/en_US.toml 1022 and 1023, verbatim.
  'api-override-tensor-space':
    'tensor override {0} has a space at the ends of its pattern or its device: llama.cpp keeps it, so the pattern matches no tensor and the device names none. Remove the space',
  'api-override-bad-device':
    'tensor override {0} names `{1}`: a device is a card name of letters, digits and `_` (CPU, ROCm0, CUDA1), and llama.cpp spells the CPU device CPU',
  // Brief 22, 22C (section 2): the two texts change to name the field the way
  // the form shows it (the manager's words stand behind them).
  'api-invalid-model-profile-id':
    "{0} cannot be a model profile name: use letters, digits, '.', '-' and '_'.",
  'api-model-profile-name-taken':
    'There is already a model profile named {0} (names are compared without letter case). Pick another name.',
  // Brief 11 (fe/briefs/11-resource-refusals.md, slice M1): the two resource
  // refusals of a model profile. Each English is section 2 and section 7's,
  // verbatim, backticks included (the GUI's sentence plus the web's next step).
  'api-model-profile-over-memory':
    '{0} does not fit the GPU memory of instance {1}: it needs {2} MiB, the GPUs of its server profile have {3} MiB. Lower its Context size or pick a smaller K-cache type or V-cache type (on its page in the instance profile), or let the server profile use more GPUs.',
  'api-model-profile-model-missing':
    '`{0}` names a model file that is not there: `{2}` is missing for instance `{1}`. Put the file at that path on the server machine, or change the Model file on this page.',
  // Brief 12 (fe/briefs/12-instance-tags.md, section 2): the bff's refusal of
  // tags. The English is crates/core/strings/en_US.toml's, verbatim.
  'api-server-bad-tags':
    '{0}: the tags {1} are not a list of at most {2} tags, each of {3} to {4} characters of a-z, 0-9 and -, none twice',
  'server-edits-dropped':
    'Your unsaved changes were dropped: you signed in with a different account. The form shows the saved settings.',
  // Slice 1c (section 5.7): run controls and live state.
  'run-start': 'Start',
  'run-stop': 'Stop',
  'run-restart': 'Restart',
  'run-starting': 'Starting llama-server…',
  'run-stopping': 'Stopping llama-server…',
  'run-restarting': 'Restarting llama-server…',
  'run-started': 'llama-server started.',
  'run-stopped': 'llama-server stopped.',
  'run-restarted': 'llama-server restarted.',
  'run-ended-failed':
    'llama-server is in the Failed state. Its log on the server says why.',
  // Brief 67 A3 (BLs5a): the reason of a failed start.
  'instance-failure': 'Reason: {0}',
  'api-instance-failed-exit-code': 'llama-server exited with code {0}.',
  'api-instance-failed-signal': 'llama-server was ended by signal {0}.',
  'api-instance-failed-timeout': 'llama-server did not become ready in time.',
  'api-instance-failed-other': 'The service ended the run with result {0}.',
  'run-failed': 'llama-server did not start.',
  'run-stop-failed': 'llama-server stopped with an error.',
  'run-timeout':
    'llama-server did not reach the expected state within a minute. The state above keeps updating.',
  // Slice S2 (section 4d): a Stop or Restart that saves snapshots for minutes.
  'run-timeout-stop':
    'llama-server did not reach the expected state within six minutes. The state above keeps updating.',
  // Brief 24, A1.2 D2: a write the manager accepted, with no state to settle on.
  'run-requested':
    'Sent. The state shown is as of now: open the instance page to follow it.',
  // Brief 24, A1.4 D1 and A1.2 D2: the link the tile's answer lines carry, to
  // the instance page.
  'run-open-page': 'Open the instance page',
  'request-failed': 'The request did not go through. Try again.',
  'session-ended-retry': 'Your session has ended. Sign in again, then retry.',
  'api-client-service-failed':
    "The service manager reported an error. The instance's log on the server says why.",
  // Slice 1c (section 5.7): start at boot.
  'boot-label': 'Start at boot',
  // PLAN GW6a: the 409 of the boot switch on an exclusive group.
  'api-exclusive-group-boot':
    'Not changed: {0} takes turns with this instance and already starts with the system. Turn that off first.',
  // Brief 127 (GW10b): the instance page's On request section.
  'on-request-title': 'On request',
  'on-request-start-hint':
    'Clients ask the gateway for a model by its name. With this ticked, a request for a model that no running instance serves can start this instance, if it has that model. The client waits while it starts.\nThe tick also lets requests stop this instance, but only to make room for one it takes turns with. Its next request starts it again.\nUnticked, no request starts or stops it, and no new turns can be set below. Start, Stop and Start at boot stay yours.\nIn pai: "pai instance gateway-start".',
  'on-request-turns-hint':
    'Tick the instances that do not fit in the GPUs together with this one: requests then run only one of them at a time. Leave out those that can run beside it.\nWhen a client asks for a model of a stopped one, the server stops the running one and starts the other in its place. The running one is not cut off: it runs for at least the time set in Settings > Gateway (2 minutes by default), and goes on serving its own clients until it has nothing left to answer. The new request waits for a limited time, set there too (15 minutes by default), then its client is told to try again later.\nThe one that stopped is not lost: the next request for one of its models brings it back, in the same way.\nA tick counts in both directions, so it shows on the other instance\'s page too, and all the ticked ones take turns with each other.\nTurns alone start and stop nothing, so a box can be ticked only with Start on request on, and the other instances need it on too. An instance without it is never stopped by a request, and while it runs no request can start the others. Turning it off here keeps the saved turns for that reason; untick them and save to end it.\nIn pai: "pai instance group".',
  'on-request-load-failed':
    'Whether requests start this instance could not be read.',
  'on-request-start-label': 'Start on request',
  'on-request-start-toggle':
    'start it when a client asks the gateway for one of its models',
  'on-request-start-on':
    'Requests for its models now start this instance when it is stopped.',
  'on-request-start-off': 'Requests no longer start or stop this instance.',
  'on-request-turns-label': 'Takes turns with',
  'on-request-turns-already': 'Takes turns with {0}',
  'on-request-turns-need-start':
    'To tick an instance here, first turn on Start on request.',
  'on-request-turns-alone': 'This node has no other instance.',
  'on-request-turns-save': 'Save turns',
  'on-request-turns-saved':
    'Saved: this instance takes turns with {0}. Nothing was stopped.',
  'on-request-turns-also': 'also turn on Start on request for: {0}',
  'on-request-turns-saved-marked':
    'Saved: this instance takes turns with {0}, and requests can start each of them.',
  'on-request-turns-also-failed':
    'The turns are saved, but Start on request could not be turned on for: {0}. Save turns tries again.',
  'on-request-turns-none': 'Saved: this instance takes turns with no other.',
  'on-request-turns-boot':
    'Not saved: only one of the instances that take turns can start with the system, and {0} already does. Turn off Start at boot on all but one.',
  'on-request-turns-gone':
    'Not saved: one of these instances is no longer there. The list was read again.',
  'on-request-effects-label': 'What requests do',
  'on-request-effect-never':
    'No request starts or stops this instance: its models answer only while it runs.',
  'on-request-effect-blocks':
    'While this instance runs, no request can start these: {0}.',
  'on-request-effect-starts':
    'A request for one of its models starts this instance when it is stopped. No other instance stops.',
  'on-request-effect-stops-others':
    'A request for one of its models starts this instance when it is stopped. Whichever of these is running stops first: {0}.',
  'on-request-effect-stops-this':
    'A request for a model of these can stop this instance: {0}.',
  'on-request-effect-unmarked':
    'No request starts or stops these, because Start on request is off on them: {0}.',
  'on-request-effect-blocked':
    'While one of them runs, no request can start this instance.',
  'on-request-effect-wait':
    'The running instance first finishes what it is answering, and runs for a minimum time. A request for another waits for a limited time, then the client is told to try again later; steady use can cause that. Both times are set in Settings > Gateway.',
  'on-request-effect-rest': 'These still take turns with each other: {0}.',
  'on-request-effect-moves': '{0} no longer takes turns with {1}.',
  // Brief 127, GW10c (GW10.17, GW10.19, GW10.20, GW10.26).
  'switching-waits': 'A client asked for it: it starts when {0} has stopped.',
  'switching-starting': 'A client asked for it.',
  'switching-when-idle':
    'A client asked for {0}: this instance stops once it has finished answering, after the times set in Settings > Gateway.',
  'switching-stops': 'Making room for {0}, which a client asked for.',
  'gateway-routes-on-request': 'On request',
  'gateway-routes-startable': 'A request starts it.',
  'gateway-routes-on-request-hint':
    'To let requests start a stopped instance, open its page and see On request.',
  'gateway-routes-blocked':
    'Cannot start on request: {0} is running, and requests cannot stop it.',
  // Slice H6b (08-hearth-h6-overview.md, H6b.5): the two words of the boot row
  // of a tile. New keys; the label of the pair is `boot-label`, reused.
  'instances-boot-on': 'On',
  'instances-boot-off': 'Off',
  'boot-toggle': 'start llama-server when the system starts',
  'boot-hint':
    "Starts llama-server when the system starts, before anyone logs in: the instance's service is enabled (Linux: systemctl enable llama.cpp@default; Windows: its start type is Automatic).",
  'boot-on': 'llama-server will start when the system starts.',
  'boot-off': 'llama-server will no longer start when the system starts.',
  'boot-load-failed': 'Whether llama-server starts at boot could not be read.',
  'boot-toggle-strata': 'start Strata when the system starts',
  'boot-hint-strata':
    "Starts Strata when the system starts, before anyone logs in: the instance's service is enabled.",
  'boot-on-strata': 'Strata will start when the system starts.',
  'boot-off-strata': 'Strata will no longer start when the system starts.',
  'boot-load-failed-strata': 'Whether Strata starts at boot could not be read.',
  // Brief 12 (fe/briefs/12-instance-tags.md, slice T1): the instance's port on
  // its page, and its own tags. Each English is section 2's, verbatim; the tile's
  // Port row reuses server-port, its Tags row instance-tags.
  'instance-tags': 'Tags',
  'instance-tags-own': 'Instance tags',
  // Brief 15 (fe/briefs/15-tag-chips.md, slice C1): the tags as chips. Each
  // English is section 2's, verbatim. instance-tags-hint is section 2's new text,
  // and instance-tags-save, instance-tags-saved and instance-tags-profile are
  // gone with the text input they served.
  'instance-tags-hint':
    'Labels you give this instance to tell it apart; they change nothing in how it runs or which requests reach it. Add one with the + button, using a-z, 0-9 and -; each change is saved at once. The tags of its server profile are shown below and are not changed here.',
  'instance-tags-from-profile': 'From the server profile',
  'instance-tag-add': 'Add tag',
  'instance-tag-new': 'New tag',
  'instance-tag-confirm': 'Add',
  'instance-tag-cancel': 'Cancel',
  'instance-tag-remove': 'Remove tag {0}',
  'instance-tag-shown': '{0} is already a tag of this instance.',
  'instance-tags-saving': 'Saving tags…',
  'instance-tag-added': 'Tag {0} added.',
  'instance-tag-removed': 'Tag {0} removed.',
  // Brief 15 C2 (fe/briefs/15-tag-chips.md, section 2): the name of the list the
  // "New tag" box points at with aria-controls.
  'instance-tag-suggestions': 'Used tags',
  // Brief 31 (fe/briefs/31-model-tags.md, slice A): the tags of a model profile,
  // a card of its page. Each English is section 2's, verbatim.
  'model-profile-tags': 'Tags',
  'model-profile-tags-own': 'Model profile tags',
  'model-profile-tags-hint':
    'Labels you give this model profile to tell it apart and to find it in the list; they change nothing in how it runs. Add one with the + button, using a-z, 0-9 and -; each change is saved at once, without Save changes.',
  'model-profile-tag-shown': '{0} is already a tag of this model profile.',
  // Slice 1c (section 5.7, 4.8): a save that timed out.
  'save-timeout':
    'Not confirmed: the service did not answer in time, so the settings may or may not have been saved. Your changes are kept; save again to be sure.',
  // Slice 2a (fe/briefs/02-models.md, section 2.7): the model profile list.
  // Slice 05b (fe/briefs/05b-profiles-nav.md, 5b.11): the nav's Profiles group.
  // 'nav-models' and 'models-title' are gone: the nav entry, the h1 and the
  // document title all say 'Model profiles'. 'Server profiles' has no key here,
  // because 05b does not show it (5b.2); 05c adds it with its page.
  'nav-profiles': 'Profiles',
  'nav-model-profiles': 'Model profiles',
  'model-profiles-title': 'Model profiles',
  'model-profiles-intro':
    'Each model profile is one model with its settings, for one engine or more. Instances of those engines can serve it.',
  'model-profiles-column-name': 'Model profile',
  // Brief 121 (MP121.1, .2, .4): the list's Engines column, its chips' empty case
  // and the confirm question of a profile on both engines.
  'model-profiles-column-engines': 'Engines',
  'model-profiles-no-engine': 'No engine',
  'model-profiles-delete-question-both':
    'Delete the model profile {0}? It is on llama.cpp and Strata: its shared settings and the settings of both engines are removed. This cannot be undone.',
  // Brief 121 NB8b (MP121.6, .7, .11): the page's parts, the shared Sampling and
  // reasoning card and the notice of a profile with no form. The coder adds them
  // to en_US.json (the `1a strings` test of App.test.tsx is its signal).
  'model-profile-part-shared': 'Every engine',
  'api-model-profile-neutral-in-form':
    '{0} is a shared setting: set it under Every engine.',
  'api-model-profile-neutral-name': '{0} is now called {1}.',
  'api-model-profile-engine-key':
    "{0} is an engine's own setting, not a shared one.",
  'model-profile-part-shared-intro':
    'These settings apply on every engine the profile is on. A client that sends its own value in a request overrides them.',
  'model-sampling-card': 'Sampling and reasoning',
  'model-sampling-default': "each engine's default",
  'model-sampling-temperature': 'Temperature',
  'model-sampling-temperature-hint':
    "How adventurous the output is. Lower = more predictable, higher = more creative.\nDefault: llama.cpp takes the model file's own value, else 0.80; Strata the model card's value for the model family.\nStrata takes 0 or more.\nKey: temperature (llama.cpp's flag --temp)",
  'model-sampling-top-k': 'Top-k',
  'model-sampling-top-k-hint':
    "Considers only the K likeliest next tokens.\nDefault: llama.cpp takes the model file's own value, else 40; Strata the model card's value.\nStrata takes 1 to 64; on llama.cpp 0 = off.\nKey: top-k",
  'model-sampling-top-p': 'Top-p',
  'model-sampling-top-p-hint':
    "Considers only the smallest set of likely tokens whose probabilities add up to P (such as 0.95).\nDefault: llama.cpp takes the model file's own value, else 0.95; Strata the model card's value.\nStrata takes above 0 to 1.\nKey: top-p",
  'model-sampling-min-p': 'Min-p',
  'model-sampling-min-p-hint':
    "Drops tokens less likely than this fraction of the likeliest one.\nDefault: llama.cpp takes the model file's own value, else 0.05; Strata the model card's value, else 0.\nStrata takes 0 to 1.\nKey: min-p",
  'model-sampling-presence': 'Presence penalty',
  'model-sampling-presence-hint':
    "Positive values discourage any token already seen, pushing toward new topics.\nDefault: 0.0, off, on both engines unless Strata's model card names one.\nStrata takes 0 or more.\nKey: presence-penalty",
  'model-sampling-repetition': 'Repetition penalty',
  'model-sampling-repetition-hint':
    "Above 1 discourages repeating recent tokens (such as 1.1).\nDefault: llama.cpp takes the model file's own value, else 1.0, off; Strata the model card's value, else 1.\nStrata takes above 0.\nKey: repetition-penalty (llama.cpp's flag --repeat-penalty)",
  'model-sampling-effort': 'Reasoning effort',
  'model-sampling-effort-hint':
    "How hard the chat template asks the model to think: a level handed to the template, neither an on/off switch nor a token limit.\nDefault: the template's own behaviour.\nOnly some templates read it; the others ignore it silently.\nKey: reasoning-effort",
  'model-profile-no-engine-notice':
    "This model profile has no engine's settings, so no instance can serve it. Delete it from the {0} list.",
  'model-profile-used-by-none': 'No instance profile serves this model.',
  // Slice IP5 (fe/briefs/22-model-sources.md, IP5.1, IP5.2, IP5.3): the plain
  // Models list. `model-profiles-column-status` and the row switch are gone with
  // the switch (IP5.1); `Used by` says who lists the model, and is the reason a
  // row's − cannot act (IP5.3). The words are the brief's.
  'model-profiles-column-used-by': 'Used by',
  'model-profiles-unused': 'No instance profile',
  // The Server page's model list keeps its switch and its word (16 17e), so
  // these two stay in the strings file with IP5: the Models list leaves them
  // (IP5.1), the Server page's list does not.
  // Slice U17c (fe/briefs/17-ux-pass.md): the sortable headers' announcements, on
  // the filter's own status line.
  'model-profiles-sorted-asc': 'Sorted by {0}, A to Z.',
  'model-profiles-sorted-desc': 'Sorted by {0}, Z to A.',
  'model-profiles-sorted-file': 'In file order.',
  // Brief 22 slice 22D4 (22 D4.1, D4.2, D4.4, D4.6): the − in the row's Actions
  // cell of the Model profiles list, its reason when it cannot act, the question
  // of its confirm row, and the line the region says when it is done. IP5.3
  // replaces the reason: an instance profile uses the model.
  'model-profiles-delete-row': 'Delete model profile {0}',
  'model-profiles-delete-in-use':
    'An instance profile uses it: remove it from that instance profile to delete this one.',
  'model-profiles-delete-question':
    'Delete the model profile {0}? Its settings are removed. This cannot be undone.',
  'model-profiles-deleted': 'The model profile {0} was deleted.',
  'model-profiles-engine-not-available': '{0} (not available)',
  'model-profiles-loading': 'Loading the model profiles…',
  'model-profiles-empty':
    'There are no model profiles yet: add one with the + below.',
  'model-profiles-load-failed': 'The model profiles could not be read.',
  // Brief 22 slice 22C1 (fe/briefs/22-model-sources.md, section 2 22C): the New
  // model profile form on the Models list, and the file half of its picker
  // (22 P.1 to P.6, as the 2026-11-26 check amends). The Hugging Face keys
  // (22 P.7 to P.12) come with slice 22C2.
  'model-profiles-new': 'New model profile',
  'model-profiles-new-title': 'New model profile',
  'model-profiles-new-note':
    'A new model profile is listed by no instance profile until you add it to one.',
  'model-profile-name': 'Name',
  // Brief 91 (91.10): the create form's hint says the name lists the model
  // profile, and that a configuration's name is asked when one is added.
  'model-profile-name-hint':
    "Letters, digits, '.', '-' and '_'. This names the model profile in lists. Clients select the name of a configuration of it, asked when one is added.",
  'model-profile-start-from': 'Start from',
  'model-source-file': 'A model file',
  // Brief 100 (M36b), section 1: the picker's third radio and its hint.
  'model-source-mtp': "The model's own MTP head",
  'draft-mtp-hint':
    'Uses the draft layers built into the model file, so no separate drafter file is needed. It is not always faster than no drafter: compare the speed with and without it.',
  // 38 F.1 (38F review): the projector picker's file radio.
  'model-source-mmproj-file': 'A projector file',
  'model-source-copy': 'A copy of another model profile',
  // Brief 23 (K1, 23 K.7): the controls of the collapsible cards.
  'cards-controls-label': 'Cards',
  'cards-expand-all': 'Expand all',
  'cards-collapse-all': 'Collapse all',
  'cards-all-expanded': 'Every card is open.',
  'cards-all-collapsed': 'Every card is closed.',
  // Brief 26 section 12 (CP.4): every profile kind can be created as a copy.
  'server-source-defaults': "llama-server's defaults",
  'server-source-copy': 'A copy of another server profile',
  'server-profile-copy-from': 'Server profile to copy',
  'server-profile-copy-hint':
    'Every setting of that profile is copied, comments included. No instance profile uses the copy until you choose it in one.',
  'server-profile-copy-choose': 'Choose a server profile',
  'instance-profile-source-new': 'A server profile',
  'instance-profile-source-copy': 'A copy of another instance profile',
  'instance-profile-copy-from': 'Instance profile to copy',
  'instance-profile-copy-hint':
    "Its server profile and every model with its placement and memory settings are copied. No instance runs the copy until you choose it on an instance's page.",
  'instance-profile-copy-choose': 'Choose an instance profile',
  // Brief 82 section 8 (slice S20b-5): the create-from picker's lead and the
  // in-use mark's words.
  'instance-profile-copy-carried': 'The copy carries:',
  'instance-profile-copy-in-use': 'In use by',
  'model-profile-copy-from': 'Model profile to copy',
  'model-profile-copy-hint':
    'Every setting of that profile is copied, comments included. No instance profile lists the copy until you add it to one.',
  'model-profile-copy-choose': 'Choose a model profile',
  'field-error-choose': 'Choose one.',
  // 22P: the picker's file half. `model-files-truncated` is the 2026-11-25
  // check's P.6a text, which replaces the 22P table's.
  'model-file-hint':
    "A .gguf file in this machine's models folder: type part of its name to narrow the list, then pick it. For a model split in parts, the list shows the first part, which loads them all.",
  // 29 F3c.7: the About text of the Model file field names the folder the picker read.
  'model-file-hint-folder':
    "A .gguf file in this machine's models folder, {0}: type part of its name to narrow the list, then pick it. For a model split in parts, the list shows the first part, which loads them all.",
  'model-files-loading': 'Reading the models folder…',
  'model-files-count': '{0} files in the models folder match.',
  // 22C1 review D2: one file is said as one, never "1 files".
  'model-files-count-one': '1 file in the models folder matches.',
  'model-files-more':
    'Showing {0} of {1} matching files: type more of the name to narrow the list.',
  'model-files-no-match': 'No file in the models folder matches.',
  'model-files-retry': 'Read the folder again',
  'field-error-pick-file': 'Pick a file from the list.',
  'model-files-empty':
    'The models folder {0} holds no .gguf file yet. Put one there (pai model-profile download can fetch one), then read the folder again; or use a Hugging Face repo.',
  'model-files-truncated':
    'The models folder holds more than the list can read, so some files are missing from it. Move the files no profile uses out of it.',
  'model-files-unreadable':
    'The models folder {0} could not be read, so no file can be picked now. Read it again later, or use a Hugging Face repo.',
  'model-files-failed':
    'The list of model files could not be read, so no file can be picked now. Read it again later, or use a Hugging Face repo.',
  'model-file-parts': '{0} parts',
  // 22P: the picker's Hugging Face half (slice 22C2). `api-hf-bad-answer` is the
  // 2026-11-25 check's P.9a text, which replaces the 22P table's, and
  // `hf-quants-empty` is out of the strings list with it (the bff answers a repo
  // with no GGUF 502 `hf-bad-answer`, never a 200 with no files).
  'model-source-hf': 'A Hugging Face repo',
  'model-profile-hf-repo': 'Hugging Face repo',
  // Brief 39 (DL1.1): the projector's and the draft's combobox names.
  'model-profile-mmproj-file': 'MMProj file',
  'model-profile-draft-model-file': 'Draft model file',
  // Brief 33, slice E1 (section 4): the Hugging Face account section of Node info.
  'hf-title': 'Hugging Face account',
  'hf-account-loading': 'Reading the account…',
  'hf-account-failed': 'The Hugging Face account could not be read.',
  'hf-intro':
    'With an account, this node can list public models that ask you to accept terms first (gated repos), and its instances can download them. It gets read access to the gated repos that account was granted, and to nothing private. Every administrator of this node uses the same account. An instance takes it up when it starts.',
  'hf-none': 'No account is connected. Public repos work without one.',
  'hf-not-configured':
    'No account can be connected yet: this node has no Hugging Face app id. Set ClientId in the [Hf] section of bff.ini on the server machine, then read again.',
  'hf-connected': 'Connected as {0}.',
  'hf-connected-unnamed':
    "Connected. Hugging Face did not give the account's name.",
  'hf-refresh-failed':
    'Hugging Face no longer renews this connection. It works until {0}: connect again before then.',
  'hf-refresh-failed-undated':
    'Hugging Face no longer renews this connection. Connect again.',
  'hf-expired':
    'The connection has expired: gated repos are not listed or downloaded. Connect again, or disconnect; then restart the running instances, which may not download until then.',
  'hf-disconnect': 'Disconnect',
  'hf-disconnect-ask':
    'Disconnect the Hugging Face account for every administrator of this node? Gated repos can no longer be listed or downloaded. A running instance may be unable to download any model until it restarts. Hugging Face tells the account by email.',
  'hf-disconnecting': 'Disconnecting…',
  'hf-disconnected': 'The account is disconnected.',
  'hf-disconnected-not-revoked':
    "The account is disconnected from this node, but Hugging Face did not confirm it. If this app is still listed in that account's settings on Hugging Face, remove it there.",
  // Brief 33, slice E2 (section 4): the device flow's words, as en_US.json
  // will hold them.
  'hf-connect': 'Connect an account',
  'hf-connect-again': 'Connect again',
  'hf-connecting': 'Asking Hugging Face for a code…',
  'hf-flow-other':
    'An account is being connected from another session. It ends by itself within 15 minutes.',
  'hf-wait-title': 'Approve on Hugging Face',
  'hf-wait-open': 'Open this page and sign in with the account to connect:',
  'hf-wait-code': 'Enter this code:',
  'hf-wait-approve':
    'Approve the request. This page then says it is connected.',
  'hf-wait-note':
    'You can leave this page while you approve. Signing out here stops it.',
  'hf-code-copy': 'Copy code',
  'hf-code-copied': 'Code copied.',
  'hf-code-copy-failed': 'Not copied: select the code and copy it.',
  'hf-code-minutes': 'The code expires in {0} minutes.',
  'hf-code-minute': 'The code expires in less than a minute.',
  'hf-code-over': "The code's time is over.",
  'hf-cancel': 'Cancel',
  'hf-cancelling': 'Cancelling…',
  'hf-cancelled': 'Cancelled: no account was connected.',
  'hf-waiting': 'Waiting for your approval on Hugging Face.',
  'hf-now-connected':
    'The account is connected. Restart a running instance for it to use the account.',
  'hf-auth-bad-answer':
    "Hugging Face's answer could not be read. Try again later.",
  'api-hf-client-id-invalid':
    'The Hugging Face app id in bff.ini is not valid. Correct ClientId in its [Hf] section, then try again.',
  'api-hf-client-rejected':
    "Hugging Face does not know this node's app id. Check ClientId in the [Hf] section of bff.ini.",
  'api-hf-flow-running':
    'An account is already being connected from another session. Try again when it has ended.',
  'api-hf-flow-denied':
    'The request was refused on Hugging Face. Nothing was connected.',
  'api-hf-flow-expired':
    'The code expired before it was approved. Connect again for a new one.',
  'api-hf-flow-ended':
    'The connection was stopped before it was approved. Connect again for a new code.',
  'api-hf-flow-failed':
    'The account was not connected. Connect again for a new code.',
  'api-hf-scope-too-wide':
    "Hugging Face gave more access than this node asks for, so it was given back and nothing was connected. The app's scopes on Hugging Face must be gated-repos only.",
  // Brief 33, slice E3 (section 4): the gated line's two links.
  'hf-repo-open': 'Open {0} on Hugging Face',
  'hf-repo-account': "Hugging Face account on this node's page",
  'hf-show-quants': 'Show quants',
  'hf-quants-loading': 'Reading the files of {0} from Hugging Face…',
  'hf-quant-legend': 'Quant',
  'hf-quant-default': "llama.cpp's default",
  'field-error-pick-quant': 'Show the quants of a repo, then pick one.',
  'field-error-hf-repo':
    'Enter the repo as owner/name, such as ggml-org/gemma-3-1b-it-GGUF.',
  'api-hf-repo-invalid':
    'Enter the repo as owner/name, such as ggml-org/gemma-3-1b-it-GGUF.',
  'api-hf-repo-unavailable':
    'Hugging Face did not show the repo {0}. Check the name. If it is gated, the account connected to this node must have accepted its terms on Hugging Face; private repos cannot be added.',
  'api-hf-repo-moved':
    'The repo {0} has moved on Hugging Face: enter its new name.',
  'api-hf-unreachable':
    "Hugging Face did not answer in time. Check this machine's network, then try again.",
  'api-hf-bad-answer':
    "Hugging Face's answer lists no GGUF file llama.cpp can load: the repo may hold none, or the answer could not be read. Check the repo's name, or try again later.",
  'api-hf-tool-missing':
    'This machine has no curl, which the web service needs to ask Hugging Face.',
  'api-hf-busy':
    'Two lists are already being read from Hugging Face. Try again in a moment.',
  // Slice 2b (fe/briefs/02-models.md, section 2b.9): the list's filter.
  'model-profiles-filter-label': 'Filter model profiles',
  // Brief 22, 22 D4.33: the hint is one short line, so it stays on one line at
  // 1280 px. The English lands in strings/en_US.json with the code.
  // Brief 24 (24 A3.2, designer's R1): the filter also matches usedBy ids.
  // Brief 31, slice B (B.3): the filter matches a tag too.
  'model-profiles-filter-hint':
    'Name, tag, model file or instance profile; case does not matter.',
  'model-profiles-tags': 'Tags:',
  'model-profiles-filter-clear': 'Clear filter',
  'model-profiles-filter-count': 'Model profiles shown: {0} of {1}.',
  'model-profiles-no-match': 'No model profiles match the filter.',
  // Slice 2d (fe/briefs/02-models.md, section 2d.10): the model profile page, the
  // keys the criteria of 2d.1 to 2d.4 use, and those of the content (2d.5 to 2d.8).
  'model-profile-back': 'All model profiles',
  'model-profile-loading': 'Loading the model profile…',
  'model-profile-load-failed': 'The model profile could not be read.',
  // Slice 22D (fe/briefs/22-model-sources.md, section 2): deleting a model
  // profile from its page. `delete-unknown` is 17f's text, brought by 22D.
  'model-profile-delete': 'Delete model profile',
  // IP5.4 and IP5.5 (fe/briefs/22-model-sources.md): the state line's switch and
  // its short texts are gone; the head gains a Used by row (its links are the
  // list's, IP5.2) and a note saying where the hardware settings live now, with
  // a link to the first instance profile's entry page. The words are the brief's.
  // 85a (85.4, 85.5): the note of the model profile page and its cache card.
  'model-profile-placement-none':
    'No instance profile serves this model yet: add it to one in {0}, which asks the name clients select. Until then it is only a template.',
  // Brief 88 (88.22, 88.23, 88c): one item per Shadow, the reason Delete waits.
  // Brief 93 (93.2, 93.6, 93.9): the Used by table of the model page, its fold
  // line and the Delete's reason, which names the section.
  'model-profile-used-by-intro':
    'Context, GPUs, layers, batch and cache are set in each configuration, not on this page.',
  'model-profile-used-by-column-profile': 'Instance profile',
  'model-profile-used-by-inline': 'Instance profile: {0}',
  'model-profile-delete-blocked':
    'Cannot be deleted while it has configurations: remove each from its instance profile first, as listed under Used by.',
  'model-profile-cache-reuse-card': 'Cache reuse',
  // IP5.5: the KV cache card keeps `cache-reuse` alone, and its intro says what
  // moved away.
  'model-profile-kv-cache-reuse-intro':
    "How much of the last prompt's cache a new request may reuse. The cache's size and types are set with the context in each instance profile that lists this model.",
  'model-profile-delete-question':
    'Delete the model profile {0}? Its settings are removed, with any unsaved changes on this page. This cannot be undone.',
  'model-profile-deleted': 'The model profile {0} was deleted.',
  // IP5.7: the bff refuses a save of a key that moved to the instance profile's
  // entry (ARCHITECTURE.md IP4): 422 model-profile-placement-key, with `field`
  // the key. The form never sends one, so this only shows for a hand-edited file.
  'api-model-profile-placement-key':
    'This setting now belongs to the instance profile: {0} cannot be saved in a model profile.',
  'api-model-profile-assigned':
    '{0} has configurations in {1}, so it cannot be deleted. Remove each configuration from its instance profile first.',
  // CM7c (brief 48 section 2): the delete's linked files, on both confirms.
  'delete-files-legend': 'Also delete its files',
  'delete-files-reading': 'Reading the files it links…',
  'delete-files-none': 'It links no file on this node.',
  'delete-files-unread':
    'Its files could not be read, so they are kept. Delete the profile alone, or cancel and try again.',
  'delete-files-not-here': 'On this operating system its files stay on disk.',
  'delete-file-model': 'Model file {0}',
  'delete-file-mmproj': 'Vision projector {0}',
  'delete-file-draft': 'Draft model {0}',
  'delete-file-in-use': 'In use by {0}: kept.',
  'delete-file-outside': 'Outside the models folder: kept.',
  'model-profile-deleted-with-files':
    'The model profile {0} was deleted. Files removed: {1} ({2}).',
  'delete-files-failed':
    'These files could not be removed and are still on disk: {0}.',
  'api-model-profile-file-shared':
    '{0} is now used by another model profile, so nothing was removed. Its box is now unavailable: delete again without it.',
  'delete-unknown':
    'Not confirmed: the manager did not answer in time, so it may or may not have been removed. The list shows it if it is still there.',
  'model-profile-settings-title': 'Model profile settings',
  'model-profile-engine': 'Engine',
  'model-profile-engine-unavailable':
    '{0} is not available on the server, so no instance can serve this model profile until it is installed again.',
  'model-profile-assets': 'Assets',
  // Brief 48, CM7d (section 2): the origin row of the head's dl.assets.
  'model-profile-origin': 'Downloaded from',
  'model-profile-origin-at': 'tag {0}, commit {1}',
  'model-profile-origin-at-commit': 'commit {0}',
  'model-profile-model-file': 'Model file',
  'model-profile-project-url': 'Project URL',
  'model-profile-draft-model': 'Draft model',
  'model-profile-drafter': 'Drafter',
  'model-profile-ngram-drafters': 'N-gram drafters',
  'model-profile-value-none': '(none)',
  // Sub-slice 2h.10 (fe/briefs/02h-model-profile-save.md, criteria 195, 196): the
  // Assets card intro, and the name of the section jump list.
  // Brief 22 (22E, revised 2026-11-29): the picker on the Assets card.
  'model-file-kept':
    "Kept as saved: this file is not in the models folder's list. Pick a file from the list to change it.",
  // Brief 49 section 2 (CM7e): the held downloads of the page, and the notice
  // of a main model whose only source is a held download.
  // Brief 51 (CM7h, fe/briefs/51-remove-held-source.md, section 4): the held
  // model-url or docker-repo has a Remove, and its removed text.
  'model-source-other':
    'This profile still names a download, {0} = {1}, which model profiles no longer hold, so every save is refused while it is there. Remove it, then save.',
  'model-source-other-remove': 'Remove {0}',
  'model-source-other-removed':
    'Save removes {0} = {1}; Discard keeps it. The profile then loads the Model file below: pick one if it is empty.',
  'model-source-download':
    'This profile still names a download, hf-repo = {0}, which model profiles no longer hold. Pick its model file from the models folder, then save: Save removes the download. To download a model, create a new model profile from Hugging Face on the Models page.',
  'mmproj-download-dropped':
    'Save removes the download mmproj-url = {0}. Pick a projector file to keep a projector.',
  'draft-download-dropped':
    'Save removes the download hf-repo-draft = {0} and its file. Pick a drafter file to keep a draft model.',
  'api-model-profile-model-not-listed':
    '{0} is no longer in the models folder. Read the folder again and pick a file.',
  'api-model-profile-bad-source':
    'Model profile {0} must name exactly one model: a file or a Hugging Face repo. Pick one of the two.',
  'api-model-profile-bad-draft-source':
    'Model profile {0} names its draft model twice, as a file and as a Hugging Face repo. Pick one of the two, or None.',
  // Brief 101 (101.1): `ple` is a plain text field in the Assets card; its label and hint.
  // Brief 103 (103.5, 103.8): the hint is shorter; Browse's file name and its two statuses.
  'model-profile-ple': 'Per-layer n-gram table',
  'model-profile-ple-hint':
    'Extra GGUF shards for the model, comma separated; paths may live anywhere. The box grows to eight rows, then scrolls.',
  'model-profile-ple-file': 'Per-layer table file',
  'browse-title-ple': 'Choose a per-layer table file',
  'model-profile-ple-listed': '{0} is already in the list.',
  'model-profile-assets-read-only':
    'The Project URL cannot be changed here yet; it stays as the file has it. The Drafter follows the draft model picked above, and the N-gram drafters follow the boxes beside their names under Speculative decoding.',
  'api-model-profile-projector-off':
    'None takes no projector, but this model profile still names {0}. Pick None again, or a projector.',
  // Brief 46 section A (19e-A): the Draft model picker lists only drafters.
  'model-files-no-drafter':
    'No drafter in the models folder: llama.cpp knows one by mtp-, dflash-, dspark- or eagle3- in its file name.',
  'browse-none-drafter':
    'No drafter in the models folder: llama.cpp knows one by mtp-, dflash-, dspark- or eagle3- in its file name.',
  'draft-plain-kept':
    'Kept as saved: {0} is a plain model, not a drafter, and this page no longer offers one. It still loads; pick a drafter or None to change it.',
  'model-profile-jump-label': 'On this page',
  // Slice 2e.1 (fe/briefs/02e-model-profile-cards.md, criterion 95): the Resource /
  // context and Embeddings cards, and the pooling options the shared texts of
  // 1.3 lack. The hints are the GUI's tooltips (en_US.toml), unchanged except
  // model-profile-context-size-hint, whose web text criterion 92 gives.
  // Slice 2h.1's Notice model-profile-partly-editable, and the read-only Notice
  // model-profile-read-only it replaced, are both out (2h.10's 194).
  'model-profile-resource-context': 'Resource / context',
  'model-profile-context-size': 'Context size',
  'model-profile-context-size-hint':
    "How many tokens of conversation the model can hold. Bigger = longer history, more VRAM for the KV cache. It can be divided among requests: see Parallel slots.\ndefault = the context the model was trained with (llama.cpp's own); with Fit to VRAM on, cut down to what fits, never below Fit min context. 0 asks for the full trained context and turns that cut off.\nFlag: --ctx-size",
  'model-profile-parallel-slots': 'Parallel slots',
  'model-profile-parallel-slots-hint':
    "How many requests can run at once. A number you set DIVIDES the context among them: 2 leaves each request half of Context size.\nDefault: auto (llama-server's own), 4 slots sharing one KV cache, so one request can use the WHOLE context. Leave it at default to give one request the model's full context.\nFlag: --parallel",
  'model-profile-unified-kv': 'Unified KV',
  'model-profile-unified-kv-hint':
    'One KV cache shared by all parallel slots, so any request can grow into the WHOLE context instead of its own share.\nOn pays off when requests are uneven (one long, others short). Off gives each slot a fixed share, so one long request cannot starve the others.\nDefault: off with Parallel slots set. With Parallel slots at default, llama-server turns it on anyway, so this is disabled.\nFlags: --kv-unified, --no-kv-unified',
  'model-profile-per-slot-context': 'Per-slot context',
  'model-profile-per-slot-context-hint':
    "Limits every slot to this many tokens. Works with Unified KV on or off.\nWith Context size at default it also sizes the KV cache as Parallel slots × this value, instead of the model's trained context: 4 slots at 32768 allocate 128k tokens.\nDefault: no limit.\nFlag: --kv-unified-per-slot",
  'model-profile-batch-size': 'Batch size',
  'model-profile-batch-size-hint':
    "How many tokens of a prompt are handled per step. Higher speeds up prefill (reading the prompt) and uses more VRAM.\nDefault: 2048 (llama.cpp's own).\nFlag: --batch-size",
  'model-profile-u-batch-size': 'U-Batch size',
  'model-profile-u-batch-size-hint':
    "How many tokens are actually computed at once. Must not exceed Batch size.\nDefault: 512 (llama.cpp's own).\nFlag: --ubatch-size",
  'model-profile-embeddings': 'Embeddings',
  'model-profile-embedding-mode': 'Embedding mode',
  'model-profile-embedding-mode-hint':
    'Serves this model as an embedding model, turning on /v1/embeddings (without it, llama-server answers 501 "This server does not support embeddings"). Only for dedicated embedding models.\nEvery input must fit in one batch: set Batch size and U-Batch size above to at least your longest text, or the request fails with "input is too large" (U-Batch size defaults to 512 tokens).\nDefault: off.\nFlag: --embeddings',
  'model-profile-pooling': 'Pooling',
  'model-profile-pooling-hint':
    "How a text's token vectors become ONE embedding. Only used in embedding mode.\nDefault: the model's own, read from its GGUF.\nnone = one vector per token; mean = their average; cls = the first token's; last = the last token's (Qwen3-Embedding); rank = the reranker head.\nA wrong choice gives no error, only vectors of the right size that search worse.\nFlag: --pooling",
  'option-mean': 'mean',
  'option-last': 'last',
  'option-rank': 'rank',
  // Slice 2e.2 (fe/briefs/02e-model-profile-cards.md, criterion 100): the KV cache,
  // Sampling overrides and Advanced cards. Every English is the en_US.toml line
  // the criterion names, unchanged except model-profile-cache-ram, whose label drops
  // "(MiB)": the unit sits after the input (criterion 89).
  'model-profile-kv-cache': 'KV cache',
  'model-profile-k-cache-type': 'K-cache type',
  'model-profile-k-cache-type-hint':
    "Compresses the K half of the KV cache. Lower types use less VRAM but reduce quality. q8_0 takes about half the memory of f16, q4_0 about a quarter.\nDefault: f16 (llama.cpp's own).\nFlag: --cache-type-k",
  'model-profile-v-cache-type': 'V-cache type',
  'model-profile-v-cache-type-hint':
    "Compresses the V half of the KV cache. Lower types use less VRAM but reduce quality; usually set to match K. q8_0 takes about half the memory of f16, q4_0 about a quarter.\nA quantized V needs flash attention: with Flash attention off, the model does not load.\nDefault: f16 (llama.cpp's own).\nFlag: --cache-type-v",
  'model-profile-flash-attention': 'Flash attention',
  'model-profile-flash-attention-hint':
    "A faster attention method: faster prefill and less KV memory.\nDefault: auto (llama.cpp's own): on wherever the backend supports it.\non forces it. off disables it, which loses most of the gain of a quantized K cache and stops a quantized V cache from loading.\nFlag: --flash-attn",
  'model-profile-cache-ram': 'Cache RAM',
  'model-profile-cache-ram-hint':
    "How much RAM may hold past prompts for reuse, in MiB, so they need not be read again. Context checkpoints count against it: on a large hybrid model with long prompts and several slots, old prompts are dropped sooner than their KV size suggests.\ndefault = 8192 MiB (llama.cpp's own), 0 on a decision model. 0 = off, -1 = no limit.\nFlag: --cache-ram",
  'model-profile-cache-reuse': 'Cache reuse',
  'model-profile-cache-reuse-hint':
    "Lets a new prompt reuse matching pieces of the cached one by shifting the KV cache, instead of reading them again. The value is the smallest piece worth reusing, in tokens.\nDefault: 0, off (llama.cpp's own). llama.cpp also turns it off, with a warning in the log, on a model with an mmproj and on one whose cache cannot shift.\nFlag: --cache-reuse",
  'model-profile-context-checkpoints': 'Context checkpoints',
  'model-profile-context-checkpoints-hint':
    "How many saved states (checkpoints) each slot keeps, so a prompt that changes partway need not be read again from the start. Matters on recurrent, hybrid and SWA models (Qwen3.5/3.8, qwen4exp, Mamba, Jamba...), which cannot rewind: without checkpoints they read the whole prompt again. No effect on a pure-attention model.\nEach checkpoint is a copy of that state in RAM; the oldest is dropped once the slot holds this many.\nDefault: 32 (llama.cpp's own). 0 = off.\nFlag: --ctx-checkpoints",
  'model-profile-checkpoint-step': 'Checkpoint step',
  'model-profile-checkpoint-step-hint':
    "The minimum distance between two checkpoints, in tokens. Smaller = a changed prompt resumes closer to the change, but more checkpoints use more RAM (those of a cached prompt also count against Cache RAM).\nDefault: 8192 (llama.cpp's own). 0 = no minimum.\nFlag: --checkpoint-min-step",
  'model-profile-backend-sampling': 'Backend sampling',
  'model-profile-backend-sampling-hint':
    "Experimental: picks the next token on the GPU that holds the model's output, instead of copying that output to the CPU first.\nOnly some samplers can run there (greedy, dist, top-k, top-p, min-p, temp, penalties, logit-bias). Any other in the chain (typical, xtc, mirostat, top-n-sigma, dry, adaptive-p) silently sends the WHOLE chain back to the CPU.\nTurned off by a grammar or JSON schema, by a Thinking budget, and by split mode tensor. A request asking for pre-sampling probabilities uses the CPU for that request.\nDefault: off (llama.cpp's own); on is the one value that changes anything. An MTP or DFlash drafter already samples on the GPU, whatever this says.\nFlag: --backend-sampling",
  'model-profile-advanced': 'Advanced',
  'model-profile-load-on-startup': 'Load on startup',
  'model-profile-load-on-startup-hint':
    'Loads this model as soon as the server starts, instead of on its first request. Read only at startup: a model profile added while the server runs is loaded on demand.\nThe server refuses to start when more model profiles load on startup than ModelsMax allows, and with ModelsMax = 0 whenever any does, so Save refuses that too.\nKey: load-on-startup (model profile only, no command-line flag)',
  'model-profile-chat-kwargs': 'Chat kwargs',
  'model-profile-chat-kwargs-hint':
    'Extra values passed to the chat template, as JSON, such as {"enable_thinking":true}.\nAdvanced: leave blank unless the model\'s documentation lists them.\nFlag: --chat-template-kwargs',
  // Slice 2e.3 (fe/briefs/02e-model-profile-cards.md, criterion 105): the Chat /
  // reasoning and Vision cards. Every English is the en_US.toml line the
  // criterion names, unchanged.
  'model-profile-chat-reasoning': 'Chat / reasoning',
  'model-profile-chat-template': 'Chat template',
  'model-profile-chat-template-hint':
    'Uses the chat template embedded in the model to format conversations, instead of built-in guesses. Recommended on, for correct tool calls and roles.\nFlag: --jinja',
  'model-profile-chat-template-toggle': 'use embedded chat template (--jinja)',
  'model-profile-prefill-assistant': 'Prefill assistant',
  'model-profile-prefill-assistant-hint':
    "What to do when a request ends with an assistant message.\nOn (default, llama.cpp's own): treat it as the start of the reply and continue it, so a client can seed the answer's opening.\nOff: treat it as a finished turn and answer it. Turn it off if a client ends on an assistant turn and the model resumes mid-sentence instead of replying.\nFlags: --prefill-assistant, --no-prefill-assistant",
  'model-profile-prefill-assistant-toggle':
    'continue a trailing assistant message (--prefill-assistant)',
  'model-profile-reasoning': 'Reasoning',
  'model-profile-reasoning-hint':
    "Whether the model thinks before answering.\nauto (recommended): follows the model's template.\non: force thinking.\noff: disable it.\nFlag: --reasoning",
  'model-profile-reasoning-format': 'Reasoning format',
  'model-profile-reasoning-format-hint':
    'How thinking is delivered to the client.\nauto = let the template decide.\ndeepseek = thinking goes in a separate channel, apart from the answer.\nnone = left inline in the answer.\nFlag: --reasoning-format',
  'model-profile-keep-past-thinking': 'Keep past thinking',
  'model-profile-keep-past-thinking-hint':
    "Sends the thinking of EVERY past assistant turn back to the model, not just the last one. It costs prompt tokens: the thinking is re-sent every turn.\nDefault: on (llama.cpp's own). on pins it; off drops it, the one value that changes anything.\nOnly works where the template supports it: llama-server says so in its log at startup.\nUse this, not preserve_thinking or preserve_reasoning in Chat kwargs below: templates read different names, so a hand-written one usually does nothing.\nFlags: --reasoning-preserve, --no-reasoning-preserve",
  'model-profile-output-budget-note':
    "The next three split one output budget in two. Thinking budget limits the thinking alone; Max output limits thinking and answer together, so the answer gets what the thinking leaves. Do not copy a model card's numbers as they are: they assume a certain context, and a budget larger than your context never takes effect.",
  'model-profile-thinking-budget': 'Thinking budget',
  'model-profile-thinking-budget-hint':
    "The most tokens the model may spend thinking. Pick it by how long you are willing to wait.\n-1 = no limit, 0 = end thinking immediately, N > 0 = that many tokens.\nDefault: -1 (llama.cpp's own).\nAt the limit llama.cpp closes the thinking block for the model, which still writes a normal answer. Only works where the template declares thinking tags.\nFlag: --reasoning-budget",
  'model-profile-budget-message': 'Budget message',
  'model-profile-budget-message-hint':
    "Text added just before thinking is closed at the budget, to steer the model into wrapping up instead of stopping mid-thought. Write it in the language the model answers in: another language invites mixed replies.\nBlank = no message (llama.cpp's own default).\nNo ';' or '#': the INI format cannot escape them, and the value would reload truncated.\nFlag: --reasoning-budget-message",
  'model-profile-max-output': 'Max output',
  'model-profile-max-output-hint':
    "The most tokens one request may generate, thinking and answer together, for clients that do not set their own limit.\n-1 = keep going until the context is full.\nDefault: -1 (llama.cpp's own).\nNot a hard limit: a client's own max_tokens always wins, higher or lower.\nFlag: --n-predict",
  'option-auto': 'auto',
  'option-minimal': 'minimal',
  'option-low': 'low',
  'option-medium': 'medium',
  'option-high': 'high',
  'option-extra-high': 'xhigh',
  'option-maximum': 'max',
  'model-profile-vision': 'Vision',
  'model-profile-vision-on-gpu': 'Vision on GPU',
  'model-profile-vision-on-gpu-hint':
    "Runs the image encoder (mmproj) on the GPU. On (default, llama.cpp's own), it holds VRAM as long as the model is loaded but only works on image requests. Off: slower image encoding, no VRAM.\nWhich GPU: see 'Vision GPU' below.\nFlags: --mmproj-offload, --no-mmproj-offload",
  'model-profile-vision-offload-toggle': 'offload the image encoder to GPU',
  'model-profile-vision-gpu': 'Vision GPU',
  'model-profile-vision-gpu-hint':
    "The GPU the image encoder runs on.\nDefault: the first GPU in this model profile's device list; with no device checked, the first GPU llama.cpp finds, which on a mixed machine is often not the one running the model. It holds VRAM there and stays idle until an image arrives.\nName a device to override both.\nFlag: --mmproj-device",
  // 2h.7's 176, 182: the note shown while the model profile has no MMProj.
  'model-profile-vision-off':
    'Used only with an MMProj file, and this model profile has none (Assets).',
  'model-profile-image-tokens-note':
    'The two limits below set how many tokens ONE image takes on dynamic-resolution vision models. They apply only with an MMProj picked above. Leave them at default to read the limit from the model.',
  'model-profile-min-image-tokens': 'Min image tokens',
  'model-profile-min-image-tokens-hint':
    'The fewest tokens each image is encoded to, on vision models with dynamic resolution.\nDefault: read from the model.\nFlag: --image-min-tokens',
  'model-profile-max-image-tokens': 'Max image tokens',
  'model-profile-max-image-tokens-hint':
    'The most tokens each image is encoded to, on vision models with dynamic resolution. Lower it to limit the prefill cost and VRAM of large images.\nDefault: read from the model.\nFlag: --image-max-tokens',
  'model-profile-device-follows-model': '(default: follows device)',
  // Slice 2e.3b (criterion 124): the line naming how the file spells a flag.
  'model-profile-written-as': 'Written as {0}',
  'model-profile-written-empty': 'Written with no value',
  // 2h.7's 177, 178, 182: the two note rows of the Hardware card.
  'model-profile-draft-file-off':
    'Draft device and Draft GPU layers apply only to a Draft model file, and this model profile has none (Assets).',
  'model-profile-moe-cache-share': 'MoE cache CPU share',
  'model-profile-moe-cache-share-hint':
    "When the MoE cache is full and a token needs an expert that is not in it, llama.cpp can either upload that expert to the GPU or let the CPU compute it from the copy in RAM. This is the share of such misses the CPU takes: 0 uploads them all, 1 computes them all on the CPU, 0.25 a quarter.\nA higher share spares PCIe traffic and costs CPU time. Experimental, like the MoE cache.\nNo effect while MoE cache is 0 (off).\nDefault: 0 (llama.cpp's own).\nFlag: --moe-cache-cpu-share",
  'model-profile-moe-cache-share-off':
    'MoE cache is off, so this share has no effect yet.',
  'field-error-share':
    'Enter a number from 0 to 1, such as 0.25 (a decimal comma also works).',
  'api-share-out-of-range': '{0} = `{1}` is outside 0 to 1',
  // Brief 95 (95.3): the note "stays as the file has it" is retired; the row is editable.
  'model-profile-moe-cache-tensor-note':
    'GPU split mode is tensor, which does not work with a MoE cache: Save will be refused. Set the cache to 0 or pick another split mode.',
  'model-profile-hardware-config': 'Hardware config',
  'model-profile-gpu-layers': 'GPU layers',
  'model-profile-gpu-layers-hint':
    "How many of the model's layers run on the GPU. The rest stay on the CPU: less VRAM, slower.\nSlider maximum = all layers, once the model file is read.\ndefault = auto (llama.cpp's own): with Fit to VRAM on, as many layers as fit; with it off, all layers, and a model too big for the GPU fails to load.\nFlag: --n-gpu-layers",
  'model-profile-moe-cpu-layers': 'MoE CPU layers',
  'model-profile-moe-cpu-layers-hint':
    "Frees VRAM by keeping the experts of this many layers on the CPU; generation gets slower. Only for MoE models: on a dense model use 'Dense FFN CPU layers' below.\nSlider maximum = the model's layer count, once the model file is read.\nDefault: 0, every expert stays on the GPU with its layer.\nFlag: --n-cpu-moe",
  'model-profile-moe-cache': 'MoE cache',
  'model-profile-moe-cache-hint':
    "VRAM set aside for recently used experts kept in RAM, so a token that needs them reads them from the card instead of over PCIe. Experimental.\nIt only acts on layers whose experts are ALL in RAM (MoE CPU layers above, or an exps=CPU Tensor placement rule); with none, llama.cpp runs without a cache.\nWith several GPUs the budget is split like the layers: by Tensor split, or by free VRAM when that is blank.\nThe model FAILS TO LOAD under Split mode tensor, and below the experts of one token.\nThe draft model never uses it, and the synthetic benchmark cannot measure it.\nDefault: 0, no cache (llama.cpp's own).\nFlag: --moe-cache-mib",
  'model-profile-dense-ffn-cpu-layers': 'Dense FFN CPU layers',
  'model-profile-dense-ffn-cpu-layers-hint':
    "Frees VRAM by keeping the feed-forward weights (most of a layer's size) of the first N layers on the CPU; attention stays on the GPU. For dense models: on a MoE model it reaches only the dense layers such a model may have, never the experts.\nDefault: every feed-forward weight stays on the GPU with its layer.\nFlag: --n-cpu-ffn",
  'model-profile-op-offload': 'Op offload',
  'model-profile-op-offload-hint':
    "Whether work on weights kept in RAM is still sent to the GPU. Worth trying when experts or other tensors are in RAM and the card sits on a narrow PCIe link: off then prefills faster, because those weights are no longer copied to the card on every prefill batch (the Qwen3.8-Flash-Next guide has the figures). Decode does not change.\nDefault: on (llama.cpp's own); off is the one value that changes anything. No effect when every weight is in VRAM.\nFlags: --op-offload, --no-op-offload",
  'model-profile-repack': 'Repack',
  'model-profile-repack-hint':
    "When loading, rearranges weights kept in RAM into the layout the CPU's fast kernels use, for the types it has them for (x86 AVX2: Q4_0, Q4_K, IQ4_NL, MXFP4; Q2_K with AVX-512).\nOnly matters without a GPU, or with No host buffer on: with a GPU, weights in RAM go to its host buffer and this does nothing.\nDefault: on (llama.cpp's own); off is the one value that changes anything. No effect when no weight is in RAM.\nFlags: --repack, --no-repack",
  'model-profile-no-host-buffer': 'No host buffer',
  'model-profile-no-host-buffer-hint':
    "Keeps weights left in RAM in ordinary memory instead of the GPU's pinned host buffer (RAM locked in place, which the GPU reads directly).\nOff (default, llama.cpp's own): pinned.\nOn: ordinary, pageable RAM, and the CPU repacks the types it can (see Repack). The copies Op offload makes then come from pageable memory, and repacked experts leave the MoE cache.\nNo effect when no weight is in RAM.\nFlag: --no-host",
  'model-profile-lazy-tensors': 'Lazy tensors',
  'model-profile-lazy-tensors-hint':
    "Saves RAM on models with very large tables: reads them from disk as needed, a row per token, instead of keeping them in memory. Only a few architectures have such tables (such as gemma4 and qwen4exp); no effect on others. Keep the GGUF on an SSD.\nDefault: auto (llama.cpp's own): lazy only for a table over 4 GiB, and off if one of the model's devices cannot memory-map (an integrated GPU).\non = lazy whatever the size and the devices; off = always in RAM (no disk reads, but all of the RAM).\nWorks whatever Load mode says.\nFlag: --lazy-mode",
  'model-profile-load-mode': 'Load mode',
  'model-profile-load-mode-default':
    'Unset: none on a ROCm instance on Linux, auto elsewhere.',
  'model-profile-load-mode-hint':
    "How this model's weights get into memory. Pick one: the modes do not combine.\nDefault: none on an instance that runs on ROCm GPUs (Linux), the framework's; auto everywhere else (llama.cpp's own). A value in the models file's [*] section wins over both.\nWhy none on ROCm: memory-mapped weights are pinned by the ROCm runtime, and the driver evicts them now and then, which stalls the model; read into RAM up front, they are not.\nThe cost: layers kept on the CPU (n-cpu-moe, or override-tensor to CPU) then sit in RAM the system cannot drop or share, and the load reads the whole file. A profile that keeps many layers on the CPU can set mmap here.\nauto: memory-maps the file (reads it on demand) unless a device can't; fastest to load.\nnone: reads the weights into RAM up front: slower, uses the model's size in RAM, but nothing can be dropped back to the file.\nmmap: always memory-maps.\nmlock: locks the weights in physical RAM WITHOUT memory-mapping: steady latency, needs room for the whole model.\nmmap+mlock: memory-maps and locks what it maps.\ndio: Direct I/O where the platform offers it.\nLazy tensors stay mapped whatever this says.\nFlag: --load-mode",
  'model-profile-fit-to-vram': 'Fit to VRAM',
  'model-profile-fit-to-vram-hint':
    'Lets llama.cpp pick the context size and GPU layers that fit your GPU memory, leaving about 1 GiB free on each GPU.\nOn by default, as in llama.cpp. For a full fit, leave Context size and GPU layers at default.\nWhen on, also leave tensor-split, Tensor placement, MoE CPU layers and Dense FFN CPU layers empty: with any of them llama.cpp fits only the context (the log warns), which can over-fill one card.\nFlag: -fit',
  'model-profile-fit-allowed':
    'auto-fit context and layers to device memory (-fit on)',
  'model-profile-fit-not-allowed':
    'needs Context size and GPU layers at default',
  'model-profile-fit-invalid':
    'llama-server refuses this value, so it cannot run this model profile. Use on or off.',
  // The three lose the trailing period, to read as one family with
  // model-profile-fit-allowed and model-profile-fit-not-allowed (2h.8 review).
  'model-profile-fit-layers-only':
    'auto-fit the GPU layers only: Context size is set (-fit on)',
  'model-profile-fit-context-only':
    'auto-fit the context only: GPU layers is set, so llama.cpp keeps your layers (-fit on)',
  'model-profile-fit-nothing':
    'nothing to fit: Context size and GPU layers are both set (-fit on)',
  'model-profile-fit-min-context': 'Fit min context',
  'model-profile-fit-min-context-hint':
    "The smallest context Fit to VRAM may cut down to. Only used with Fit to VRAM on.\nDefault: 4096 (llama.cpp's own).\nFlag: --fit-ctx",
  'model-profile-fit-free-vram': 'Fit free VRAM',
  'model-profile-fit-free-vram-hint':
    "How much VRAM Fit to VRAM leaves free, in MiB: one number for every device, or a comma-separated list in device order (such as 2048,1024). Only used with Fit to VRAM on.\nBlank = 1024 per device (llama.cpp's own).\nFlag: --fit-target",
  'model-profile-draft-device': 'Draft device',
  'model-profile-draft-device-hint':
    "The GPU for a separate draft model file. Pin it to ONE device: MTP heads crash on an automatic multi-GPU split.\nA full-vocabulary DFlash or DSpark drafter under a layer split must sit on the GPU with the last layers, or it aborts at load; picking the file pins it there for you.\nDisabled with built-in MTP heads, which share the main model's GPU.\nBlank = automatic, same as the model.\nFlag: --device-draft",
  'model-profile-draft-gpu-layers': 'Draft GPU layers',
  'model-profile-draft-gpu-layers-hint':
    "How many layers of a separate draft model file run on the GPU.\nFor an MTP head file, which has no layers, 99 puts the draft on the GPU and 0 on the CPU.\nPin a device above: MTP heads crash on an automatic multi-GPU split.\nDisabled with built-in MTP heads.\nDefault: auto, llama.cpp chooses (llama.cpp's own).\nFlag: --n-gpu-layers-draft",
  'model-profile-device-same-as-model': '(auto / same as model)',
  // Brief 14 (fe/briefs/14-gpu-distribution.md), section 2: the GPU distribution
  // card. GD1's keys, from model-profile-gpu-distribution to
  // api-device-bad-name, then GD2's (the weights).
  // Every English is the brief's, the web text of the column that says "web".
  'model-profile-gpu-distribution': 'GPU distribution',
  // 22 D4.31 as its D1 review (2026-11-27) amends it: the intro is the card's
  // first sentence alone, and the rest of the old string, word for word with
  // its `\n` breaks, is the new `-about` key the card's About panel shows.
  'model-profile-gpu-distribution-intro':
    'Which GPUs run THIS model and how much each holds, saved to models.ini.',
  'model-profile-gpu-distribution-about':
    "Check nothing to use every GPU the server profile allows. With two GPUs of different sizes, check both and give the bigger one more; left on Auto, the split follows free VRAM at load, not an even cut. Under split mode layer, once the model file is read, each GPU takes a number of blocks: the model's blocks and its output layer, shared out top to bottom. Otherwise the weights are ratios: 3 and 1 give 75% and 25%. The checked GPUs, top to bottom, are the split order: Move up and Move down change it; the first one is llama.cpp's main GPU.\nKeys: split-mode, device, tensor-split.",
  'model-profile-split-mode': 'GPU split mode',
  'model-profile-split-mode-hint':
    'How THIS model is divided between GPUs. Does nothing with one GPU checked. Same on CUDA and ROCm.\nlayer (default): each GPU takes a consecutive run of blocks, in the proportion of its weight. Fastest prefill; copes with a slow link between GPUs.\nnone: one GPU, the first checked row; other checked rows go unused.\ntensor (experimental): the GPUs act as one device, and all weights and the KV cache are divided by the ratio (blank = even). Fastest decode, needs a fast link. Flash attention must not be off, Fit to VRAM is skipped (set Context size yourself), some architectures refuse to load, and llama.cpp tunes it for CUDA with no guarantees on other backends.\nrow (deprecated, use tensor): weights are split by rows by the ratio (CUDA/ROCm; Vulkan falls back to layer). The KV cache follows the layer cut.\nFlag: --split-mode',
  'model-profile-split-layer': 'layer: split by blocks (default)',
  'model-profile-split-none': 'none: single GPU',
  'model-profile-split-tensor':
    'tensor: tensor parallel across GPUs (experimental)',
  'model-profile-split-row': 'row: split matrices by rows (deprecated)',
  'model-profile-gpus': 'GPUs',
  'model-profile-gpu-detecting': 'Detecting GPUs…',
  'model-profile-gpu-failed':
    "The host's GPU list could not be read. The GPUs this profile names are shown; to add another, open the page again.",
  'model-profile-gpu-no-probe':
    "No GPU list: the engine's device probe gave no answer on this host.",
  'model-profile-gpu-none-found': 'No GPU found on this host.',
  'model-profile-gpu-probed-at': 'Free memory as of {0}.',
  'model-profile-gpu-memory': '{0} GiB, {1} GiB free',
  'model-profile-gpu-not-detected': '(not detected)',
  'model-profile-gpu-move-up': 'Move up',
  'model-profile-gpu-move-down': 'Move down',
  // GD1.9, back on the instance profile's model entry with slice IP6d (brief
  // 26, R15): what the Move announces in the card's live region.
  'model-profile-gpu-moved': '{0}: position {1} of {2}',
  'api-device-bad-name':
    '{0}: `{1}` is not a device llama.cpp accepts: no spaces, none of ; # =, not CPU, and none only alone',
  // GD2: the weights (tensor-split).
  'model-profile-gpu-weight': 'Weight',
  'model-profile-gpu-share': 'Share: {0}',
  'model-profile-gpu-share-auto': 'auto',
  'model-profile-gpu-share-even': 'even',
  'model-profile-gpu-share-unused': 'unused',
  'model-profile-gpu-auto': 'Auto',
  'model-profile-gpu-even': 'Even',
  // GD2.6, back on the instance profile's model entry with slice IP6d (brief
  // 26, R15): the GPUs fieldset's line when a checked row's weight is not a
  // number of 0 or more.
  'model-profile-gpu-weights-incomplete':
    'Give every checked GPU a weight of 0 or more, or clear them all for Auto.',
  'model-profile-gpu-split-without-device':
    "This profile's tensor-split {0} applies to every GPU llama.cpp finds, in its order. Checking GPUs here replaces it.",
  'api-tensor-split-format':
    'tensor-split = `{0}` is not a list of up to 15 numbers of 0 or more, separated by , or /',
  // Brief 21 (fe/briefs/21-tensor-placement.md), section 2, sub-slice TP1: the
  // Tensor placement card. Every English is the brief's.
  'model-profile-tensor-placement': 'Tensor placement',
  // 22 D4.31 as its D1 review (2026-11-27) amends it: same split, the card's
  // first sentence in the intro, the rest in the new `-about` key.
  'model-profile-tensor-placement-intro':
    'Exceptions to the GPU distribution above: tensors that go on a device of their own, whatever their layer does.',
  'model-profile-tensor-placement-about':
    'On a MoE model, sending the experts of some layers to the CPU frees the most VRAM, as MoE CPU layers does for the first ones. llama.cpp also keeps the embedding table in RAM even when it reports every layer on the GPU: put it on a GPU to reclaim that memory, if the card has room. The first rule that matches a tensor wins.\nKey: override-tensor.',
  'model-profile-ot-rules': 'Rules',
  'model-profile-ot-none': 'No rules: every tensor goes where its layer goes.',
  'model-profile-ot-format': String.raw`Layers: empty for every layer, or numbers and ranges such as 10-12, 15. Pattern: a regular expression searched in each tensor's name, such as blk\.1[0-9]\..*_exps.`,
  'model-profile-ot-rule': 'Rule {0}',
  'model-profile-ot-tensor': 'Tensor',
  'model-profile-ot-layers': 'Layers',
  'model-profile-ot-pattern': 'Pattern',
  'model-profile-ot-goes-on': 'Goes on',
  'model-profile-ot-cpu': 'CPU: system memory',
  'model-profile-ot-no-device': '(no device)',
  'model-profile-ot-add': 'Add rule',
  'model-profile-ot-remove': 'Remove {0}',
  'model-profile-ot-kind-embd': 'Embedding table (token_embd)',
  'model-profile-ot-kind-ple': 'Per-layer embeddings (per_layer_token_embd)',
  'model-profile-ot-kind-output': 'Output head (output)',
  'model-profile-ot-kind-layer': 'Whole layer (blk.N.*)',
  'model-profile-ot-kind-attn': 'Attention (attn_*)',
  'model-profile-ot-kind-ssm': 'Linear attention / SSM (ssm_*)',
  'model-profile-ot-kind-ffn': 'Dense FFN (ffn_up/down/gate)',
  'model-profile-ot-kind-ffn_up': 'Dense FFN up (ffn_up)',
  'model-profile-ot-kind-ffn_gate': 'Dense FFN gate (ffn_gate)',
  'model-profile-ot-kind-ffn_down': 'Dense FFN down (ffn_down)',
  'model-profile-ot-kind-exps': 'MoE experts (ffn_*_exps)',
  'model-profile-ot-kind-exps_up': 'MoE experts up (ffn_up_exps)',
  'model-profile-ot-kind-exps_gate': 'MoE experts gate (ffn_gate_exps)',
  'model-profile-ot-kind-exps_down': 'MoE experts down (ffn_down_exps)',
  'model-profile-ot-kind-shexp': 'MoE shared expert (ffn_*_shexp)',
  'model-profile-ot-kind-router': 'MoE router (ffn_gate_inp)',
  'model-profile-ot-kind-custom': 'Custom regex…',
  // Brief 21, sub-slice TP2 (section 2): Rules as text, its hint, the page's
  // own checks on a rule. Every English is the brief's.
  'model-profile-ot-text': 'Rules as text',
  'model-profile-ot-text-hint':
    'The whole value as llama.cpp reads it: rules <pattern>=<device> joined by commas, the first match winning. Paste a value from a guide here, or change the order of the rules. Applied when you press Enter or leave the field.\nFlag: --override-tensor',
  // 21 T.11, back on the instance profile's model entry with slice IP6d
  // (brief 26, R15): the four keys of the Save checks, their English as brief
  // 21 gives it and as git history holds it.
  'model-profile-ot-layers-bad':
    'Layers {0} is not a list of layers. Write numbers from 0 to 999 and ranges such as 10-12, 15, at most 256 layers, or leave it empty for every layer.',
  'model-profile-ot-pattern-empty': 'Write a pattern, or pick a tensor kind.',
  'model-profile-ot-pattern-separator':
    'A pattern cannot hold , or =: llama.cpp splits the rules on them, and neither can be escaped. Write the pattern without them (a range such as {1,2} as a class or an alternative).',
  'model-profile-ot-device-missing': "Pick where this rule's tensors go.",
  // Brief 21, sub-slice TP3 (section 2, as the TP3 check amends it): the
  // coverage line of a rule and the cut list. Every English is the brief's.
  'model-profile-ot-tensors-one': '1 tensor, {0}',
  'model-profile-ot-tensors-many': '{0} tensors, {1}',
  'model-profile-ot-matches-none': 'matches no tensor of this model',
  'model-profile-ot-all-taken':
    'every tensor it matches is taken by an earlier rule',
  'model-profile-ot-more-taken': '; {0} more taken by an earlier rule',
  'model-profile-ot-unreadable':
    'this pattern cannot be read here, so its tensors are not counted',
  'model-profile-ot-truncated':
    'The model has more tensors than the page received: the counts cover the first {0}.',
  // Brief 19 (fe/briefs/19-layer-sliders.md), section 2, sub-slice LS1: the
  // model facts read and the per-GPU block controls. LS1 adds the keys from
  // model-profile-model-facts-reading to model-profile-gpu-output-layer and
  // changes the card's intro; the rest of the table is LS2's.
  'model-profile-model-facts-reading': 'Reading the model file…',
  'model-profile-model-facts': 'Model file: {0} blocks.',
  'model-profile-model-facts-moe':
    'Model file: {0} blocks, with experts: {1} per layer, {2} used per token.',
  'model-profile-model-facts-moe-plain':
    'Model file: {0} blocks, with experts.',
  'model-profile-model-facts-none':
    'No layer counts: {0}. The GPU weights stay ratios, and the layer fields have no slider.',
  'model-profile-model-facts-failed':
    "The model file's layer counts could not be read. The GPU weights stay ratios, and the layer fields have no slider; open the page again to retry.",
  'api-model-info-fetched':
    'its model is fetched at startup (`{0}`), so its layer facts are unknown until it is downloaded',
  'api-model-info-missing': 'the model file `{0}` is not there',
  'api-model-info-unreadable': '`{0}` is not a readable model file',
  'model-profile-gpu-blocks': 'Blocks',
  'model-profile-gpu-blocks-budget':
    'The checked GPUs share {0} places: {1} blocks and the output layer.',
  'model-profile-gpu-blocks-auto':
    'Auto: llama.cpp shares the {0} places by free memory at load. Choose Even to set the blocks yourself.',
  'model-profile-gpu-blocks-malformed':
    'tensor-split {0} is not a list of numbers of 0 or more. Choose Even to set the blocks yourself, or Auto.',
  'model-profile-gpu-blocks-value': '{0} of {1}: {2}',
  'model-profile-gpu-blocks-nothing': 'nothing',
  'model-profile-gpu-block-one': 'block {0}',
  'model-profile-gpu-blocks-range': 'blocks {0}-{1}',
  'model-profile-gpu-block-plus-output': 'block {0} + output',
  'model-profile-gpu-blocks-plus-output': 'blocks {0}-{1} + output',
  'model-profile-gpu-output-layer': 'output layer',
  // LS2a (19 G.13, 19 G.14): the layer sliders' value text, and the two reason
  // paragraphs of MoE CPU layers. The three changed rows of section 2 are
  // amended above, at their own keys.
  'model-profile-layers-value': '{0} of {1}',
  'model-profile-moe-reading':
    'Reading the model file to see whether it has experts…',
  'model-profile-moe-dense':
    'This model has no experts (a dense model), so MoE CPU layers does nothing for it. Use Dense FFN CPU layers below.',
  // LS2b (19 G.16 to G.19, fe/briefs/19-layer-sliders.md section 2): the
  // device lists of the Draft device and Vision GPU selects, and the device
  // bound refusal. The English is the brief's, verbatim; the refusal line has
  // no closing full stop (02h 150).
  'model-profile-device-option': '{0}: {1}',
  'model-profile-device-option-missing': '{0} (not detected)',
  'model-profile-device-none': 'none: not on a GPU',
  'api-model-profile-device-outside':
    "{2} = {3} names a GPU outside the GPUs of {1}'s server profile, so model profile {0} may not use it. Pick one of those GPUs, or let the server profile use more first.",
  // Slice 2e.5 (fe/briefs/02e-model-profile-cards.md, criterion 116): the Speculative
  // decoding card. Every English is the en_US.toml line the criterion names
  // (367 to 397), unchanged.
  'model-profile-speculative-decoding': 'Speculative decoding',
  'model-profile-draft-model-group': 'Draft model',
  'model-profile-draft-n-max': 'Draft n-max',
  'model-profile-draft-n-max-hint':
    "The most tokens a draft proposes per step. DFlash limits this to the size it was trained for, minus one (the Draft file row shows it).\nDefault: 3 (llama.cpp's own).\nFlag: --spec-draft-n-max",
  'model-profile-draft-p-min': 'Draft p-min',
  'model-profile-draft-p-min-hint':
    "How sure the drafter must be, 0 to 1. Drafting stops at the first token below this, so the model checks a shorter batch instead of tokens it would reject.\nDefault: 0, never stops early (llama.cpp's own).\nFlag: --spec-draft-p-min",
  'model-profile-draft-n-min': 'Draft n-min',
  'model-profile-draft-n-min-hint':
    "The shortest draft worth checking. A shorter one, usually cut by Draft p-min, is thrown away, and that step generates one token normally. Raise it when short drafts cost more to check than they save.\nDefault: 0, keeps any length (llama.cpp's own).\nFlag: --spec-draft-n-min",
  'model-profile-draft-n-ubatch': 'Draft n-ubatch',
  'model-profile-draft-n-ubatch-hint':
    "How many tokens the draft computes at once. Smaller spares VRAM, at the cost of more passes when the drafter catches up on a long prompt. Applies to built-in MTP heads too.\nDefault: 0, the model's U-Batch size (llama.cpp's own).\nFlag: --spec-draft-n-ubatch",
  'model-profile-draft-cache-note':
    "The draft keeps its OWN KV cache, which does not follow the model's: it stays at f16 unless you set it here. Quantize it to reclaim VRAM. Unlike the placement settings above, these two also apply to MTP heads built into the main model.",
  'model-profile-draft-k-cache-type': 'Draft K-cache type',
  'model-profile-draft-k-cache-type-hint':
    "Compresses the K half of the draft's KV cache. A draft context is small, so this matters most with a separate draft model and a large context.\nDefault: f16, NOT the model's K-cache type.\nFlag: --spec-draft-type-k",
  'model-profile-draft-v-cache-type': 'Draft V-cache type',
  'model-profile-draft-v-cache-type-hint':
    "Compresses the V half of the draft's KV cache. Usually matched to Draft K-cache type. A quantized V needs flash attention.\nDefault: f16, NOT the model's V-cache type.\nFlag: --spec-draft-type-v",
  'model-profile-match-length': 'Match length',
  'model-profile-match-length-hint':
    "How many recent tokens must match before a draft is proposed. Below 16, llama.cpp warns that drafts may be poor.\nDefault: 24 (llama.cpp's own).\nFlag: --spec-ngram-mod-n-match",
  'model-profile-min-draft': 'Min draft',
  'model-profile-min-draft-hint':
    "The fewest tokens a draft must have to be proposed, 0 to 1024.\nDefault: 48 (llama.cpp's own).\nFlag: --spec-ngram-mod-n-min",
  'model-profile-max-draft': 'Max draft',
  'model-profile-max-draft-hint':
    "The most tokens drafted per step, 0 to 1024.\nDefault: 64 (llama.cpp's own).\nFlag: --spec-ngram-mod-n-max",
  'model-profile-lookup-n-gram': 'Lookup n-gram',
  'model-profile-ngram-simple-lookup-hint':
    "How many recent tokens are looked up in the context (the n-gram), 1 to 1024.\nDefault: 12 (llama.cpp's own).\nFlag: --spec-ngram-simple-size-n",
  'model-profile-draft-m-gram': 'Draft m-gram',
  'model-profile-ngram-simple-draft-hint':
    "How many tokens are drafted after a match (the m-gram), 1 to 1024.\nDefault: 48 (llama.cpp's own).\nFlag: --spec-ngram-simple-size-m",
  'model-profile-ngram-map-lookup-hint':
    "How many recent tokens are looked up in the context (the n-gram), 1 to 1024.\nDefault: 12 (llama.cpp's own).\nFlag: --spec-ngram-map-k-size-n",
  'model-profile-ngram-map-draft-hint':
    "How many tokens are drafted after a match (the m-gram), 1 to 1024.\nDefault: 48 (llama.cpp's own).\nFlag: --spec-ngram-map-k-size-m",
  'model-profile-ngram-map-values-lookup-hint':
    "How many recent tokens are looked up in the context (the n-gram), 1 to 1024.\nDefault: 12 (llama.cpp's own).\nFlag: --spec-ngram-map-k4v-size-n",
  'model-profile-ngram-map-values-draft-hint':
    "How many tokens are drafted after a match (the m-gram), 1 to 1024.\nDefault: 48 (llama.cpp's own).\nFlag: --spec-ngram-map-k4v-size-m",
  'model-profile-min-hits': 'Min hits',
  'model-profile-min-hits-hint':
    "How many times an n-gram must have been seen before what follows it is proposed. Higher drafts less often but more reliably.\nDefault: 1 (llama.cpp's own).\nFlag: --spec-ngram-map-k4v-min-hits",
  // Sub-slice 2h.9 (fe/briefs/02h-model-profile-save.md, criterion 193): the two
  // reason lines of the Speculative decoding card's groups. 2h.10's 198
  // rewords the draft one: the Assets row it points to is "Draft model".
  'model-profile-draft-group-off':
    'Used only with a draft: a Draft model or a Drafter, and this model profile has neither (Assets).',
  // Brief 74 (NP): the box moved into each group's h4; the refused line is new.
  'model-profile-ngram-group-refused':
    'A setting below was refused: tick {0} to correct it.',
  // Brief 43 1.1: the card's intro says this once, above every group.
  'model-profile-speculative-intro':
    'Draft model applies to the drafter picked in Assets. An n-gram drafter drafts from the context, needs no draft model and can run beside one: tick it to run it and show its settings; unticked, they are hidden and saved as they are.',
  'model-profile-ngram-cache-hint':
    "Drafts tokens from the text already in the context through llama.cpp's n-gram cache. It has no settings, and this page sets no cache files, so it learns from the context only.\nDefault: off.\nFlag: --spec-type ngram-cache",
  'model-profile-ngram-unknown-hint':
    'llama.cpp knows no speculative type of this name, so the model cannot load while spec-type lists it. Untick it and save to remove it.',
  // H11a.2 (fe/briefs/08-hearth-h10-h11.md, section 2): the line under the
  // model profile's h1, the engine and the model file it points at.
  // Slice 13 (fe/briefs/13-node-about.md, section 2): the host in the nav, the
  // About page, and the boot state that comes with the instances list.
  'nav-about': 'About',
  // Brief 36 (NS3): the Settings group and its Network page.
  'nav-settings': 'Settings',
  'nav-settings-network': 'Network',
  'settings-network-title': 'Network',
  'settings-loading': 'Loading the settings…',
  'settings-failed': 'The settings could not be read.',
  'settings-web-title': 'Web UI',
  'settings-web-intro':
    'Where this web UI listens (Bind and Port in the [Bff] section of bff.ini).',
  'settings-gateway-title': 'Gateway',
  // Brief 111 (GS111a): the synopsis of paths, models and instances.
  'gateway-routes-title': 'Gateway live traffic',
  'gateway-show-traffic': 'Show live traffic',
  'gateway-traffic-opens-tab': '(opens in a new tab)',
  'gateway-traffic-not-installed': 'The gateway is not installed on this node.',
  'gateway-traffic-session-ended':
    'Your session has ended. Sign in to see the live numbers again.',
  // Brief 132 (LT4a): the still tree.
  'gateway-traffic-animation': 'Animation',
  'gateway-traffic-clients': 'Clients',
  'gateway-traffic-self': 'The gateway itself',
  'gateway-traffic-none': 'No model answers here.',
  'gateway-traffic-unknown-paths': 'Paths not known',
  'gateway-traffic-unknown-paths-hint':
    'The gateway does not say which paths these models answer.',
  // Brief 132 (LT4b): the stream, the words and the tokens per second.
  'gateway-traffic-serving': '{0} serving',
  'gateway-traffic-in': '{0} in',
  'gateway-traffic-working': '{0} working',
  'gateway-traffic-out': '{0} out',
  'gateway-traffic-waiting': '{0} waiting',
  'gateway-traffic-answered': '{0} answered',
  'gateway-traffic-legend-in': 'In: to the engine, no answer yet',
  'gateway-traffic-legend-out': 'Out: the answer, on its way back',
  'gateway-traffic-legend-working': 'Working: no direction known',
  'gateway-traffic-legend-waiting': 'Waiting: not sent yet',
  'gateway-traffic-speed-reading': 'Reading {0} tokens/s',
  'gateway-traffic-speed-answering': 'Answering {0} tokens/s',
  'gateway-traffic-speed-last': 'Last answer: read {0}, answered {1} tokens/s',
  'gateway-traffic-speed-last-read': 'Last answer: read {0} tokens/s',
  'gateway-traffic-speed-last-answered': 'Last answer: answered {0} tokens/s',
  'gateway-traffic-note-speed':
    "Tokens and tokens per second are the engine's for that model, all paths together. The tokens are shown while it reads or answers one request at a time; those of a prompt include the part kept from an earlier request, the speed does not. Requests sent straight to an instance's own port are not drawn.",
  'gateway-traffic-count-reading-of': 'Reading {0} of {1} tokens',
  'gateway-traffic-count-reading-of-short': 'Reading {0} of {1}',
  'gateway-traffic-count-reading': 'Reading {0} tokens so far',
  'gateway-traffic-count-answering': 'Answering, {0} tokens so far',
  'gateway-traffic-speed-alone': '{0} tokens/s',
  'gateway-traffic-fold-state': '{0} {1}',
  'gateway-traffic-fold-notes': 'Notes: {0}',
  'gateway-traffic-all-folded': 'Every path is collapsed.',
  'gateway-traffic-all-open': 'Every path is expanded.',
  'gateway-traffic-open-settings': "Open the gateway's settings",
  'gateway-traffic-lost':
    'The live numbers are not arriving. The page keeps trying.',
  'api-gateway-traffic-full':
    'Too many live pages are open at once. Close another one: the numbers then start here by themselves.',
  'api-gateway-traffic-unsupported':
    'The gateway running now does not say what it is serving, so no numbers are shown.',
  'gateway-routes-loading': 'Loading the models the gateway offers…',
  'gateway-routes-checking': 'Not checked by the gateway yet.',
  'gateway-routes-not-answering': 'Not answering the gateway.',
  'gateway-routes-not-listed':
    'Does not offer this name yet: restart the instance to apply it.',
  // Brief 124 (GS124.4, GS124.7b).
  'settings-gateway-client-url': 'Client base URL',
  'gateway-routes-empty-link': 'Add a configuration to an instance profile',
  'settings-gateway-file-unreadable':
    'The manager could not read {0} on the server, so the address and limits cannot be shown or changed here. A running gateway keeps the ones it started with, but it cannot start again until the file can be read. Correct the file, then reload this page.',
  'gateway-routes-empty':
    'No model is offered yet: no instance serves a configuration.',
  'gateway-routes-off': 'The gateway is not running, so it offers no model.',
  'gateway-routes-starting':
    'The gateway is starting: its models show once it answers.',
  // Brief 111b (GS111.19): what the status region says.
  'gateway-routes-now-available': '{0} is now available through the gateway.',
  'gateway-routes-now-unavailable':
    '{0} is no longer available through the gateway.',
  'gateway-routes-changed':
    '{0} models changed availability: the list shows which.',
  'gateway-routes-read-failed':
    'Could not read the models the gateway offers. The page keeps trying.',
  'api-gateway-unreachable':
    'The gateway did not answer: it may be starting or stopped.',
  'settings-gateway-not-installed':
    'The gateway is not installed on this node, so it has no address.',
  'settings-instances-title': 'Instances',
  'settings-instances-intro':
    'New instances take a free port from this range (EnginePorts in the [Node] section of manager.ini). An instance already outside it keeps its port.',
  'settings-port-range': 'Port range',
  'settings-default': '(default)',
  // Brief 55 (NS4c): the Gateway address and the Instances port range, saved on
  // their own. The texts mirror en_US.json (the App strings test checks them).
  'bind-legend': 'Listens on',
  'bind-all': 'All interfaces',
  'bind-all-hint':
    'Every address of this machine, IPv4 and IPv6, including ones it gets later.',
  'bind-some': 'Only these',
  'bind-localhost': 'localhost',
  'bind-address-public': '{0} (public)',
  'bind-iface-down': 'down',
  'bind-iface-no-address': 'no address now',
  'bind-iface-missing': 'not on this machine now',
  'bind-reach-network':
    'Reachable from other machines, over plain HTTP: what is sent to it crosses the network unencrypted.',
  'bind-reading': 'Reading the interfaces…',
  'bind-none-found': 'This machine has no network interface besides loopback.',
  'bind-read-failed':
    'The interface list could not be read. The saved choice is shown, and saving still works.',
  'bind-read-again': 'Read the interfaces again',
  'bind-words-all': 'all interfaces',
  'bind-error-choose': 'Choose All interfaces or Only these.',
  'bind-error-none':
    'Tick localhost or at least one interface, or choose All interfaces.',
  'bind-public-question': 'Save this address?',
  'bind-confirm-save': 'Save',
  // Brief 66 slice 66c (criteria BI): the instance page's Address section.
  'bind-public-instance':
    'Public address in this choice: {0}. Unless a firewall or router blocks it, anyone on the internet can reach this instance over plain HTTP, and it answers without a key unless its server profile sets one.',
  'instance-port-dynamic': 'Dynamic',
  'instance-bind-legacy':
    'Its address is still {0}, set by an earlier version. Choose where it listens and save to replace it.',
  'instance-bind-from-profile':
    "Its address comes from its server profile's Hostname. Choose where it listens and save to set it here.",
  'instance-bind-saved': 'Saved: it listens on port {0} on {1}.',
  'instance-bind-saved-noport': 'Saved: it listens on {0}.',
  'instance-bind-saved-restart':
    'Saved: restart it to listen on port {0} on {1}.',
  'instance-bind-saved-same':
    'Saved: it already listens on port {0} on {1}, so nothing restarts.',
  'instance-bind-restart-question':
    'Save the new address and restart it? It stops answering while it starts again and reloads its models.',
  'instance-bind-restart-confirm': 'Save and restart',
  'instance-bind-no-free-port':
    "Every port from {0} to {1}, the node's engine range, is taken, so no port could be drawn. Untick Dynamic and type a port, or widen the range on Settings > Network.",
  'instance-address-none':
    'It has no address right now: none of its interfaces has one.',
  'settings-gateway-confirm-save': 'Save with public address',
  'bind-public-gateway':
    'Public address in this choice: {0}. Unless a firewall or router blocks it, anyone on the internet can reach the gateway over plain HTTP, and the keys clients send cross it unencrypted.',
  // Brief 66 (66b): the Web UI section's words (section 6).
  'bind-public-web':
    'Public address in this choice: {0}. Unless a firewall or router blocks it, anyone on the internet can reach the web UI over plain HTTP, and the password you sign in with crosses it unencrypted.',
  'settings-web-move-bind-question':
    'Move the web UI to port {0} on {1}? The web service restarts in a few seconds, this page stops answering, and you sign in again at its new address.',
  'settings-web-move-bind-network':
    'On {0} the web UI is open to the network over plain HTTP: the password you sign in with crosses it unencrypted.',
  'settings-web-bind-unchanged':
    'Saved: the web UI already listens on port {0} on {1}, so nothing restarts.',
  'settings-web-moved-bind-command':
    'pai node set web-listen --bind {0} --port {1}',
  'settings-bind-legacy':
    '{0} still holds the address {1}, written by an earlier version. Choose where it listens and save to replace it.',
  'api-bind-invalid':
    'The manager does not accept this choice: All interfaces alone, or localhost and interface names.',
  'api-bind-loopback-interface':
    'A loopback interface cannot be chosen by name. Tick localhost instead.',
  'api-bind-interface-unknown':
    'No interface named {0} is on this machine now. Untick it, or connect it again, then save.',
  'api-bind-no-address':
    'None of the chosen interfaces has an address right now, so the service would listen on nothing. Tick localhost or an interface with an address.',
  'settings-port': 'Port',
  'settings-port-out-of-range': 'Enter a port from 1024 to 65535.',
  'settings-bind-unavailable':
    'Nothing can listen on port {0} at one of the chosen addresses: another program holds it there. Pick another port.',
  'settings-range-save': 'Save range',
  'settings-error-empty': 'Enter a value, or tick default to use the default.',
  'settings-gateway-restart-failed':
    'Saved, but restarting the gateway failed. Its journal on the server says why (journalctl -u private-ai-gateway).',
  'settings-range-saved': 'Saved: new instances take ports from {0}.',
  'settings-rebased':
    'Changed elsewhere: read again, your value kept. Save to write it over the new one.',
  'settings-rebased-clean':
    'This setting changed elsewhere to the value you had set: nothing left to save.',
  'settings-rebase-failed':
    'Not saved: this setting changed elsewhere after the page was read, and reading it again failed. Save again to retry.',
  'api-node-port-in-engine-range':
    "Port {0} is inside the instances' port range {1}. Pick a port outside it, or change the range under Instances.",
  'api-node-listen-unavailable':
    "Nothing can listen on {0} on the server: another program holds the port, or the IP address is not one of the server's. Pick another port, or 0.0.0.0 for every interface.",
  'settings-range-invalid':
    '{0} is not a port range. Write two ports from 1024 to 65535 joined by a dash, the first not above the second, such as 23620-23699.',
  'api-engine-ports-hold-component':
    'The range {0} holds port {2}, where {1} listens. Pick a range without it.',
  'settings-holder-bff': 'the web UI',
  'settings-holder-gateway': 'the gateway',
  // Brief 57 (NS5d): the web UI's own address, moved from Settings. The texts
  // mirror en_US.json (the App strings test checks them).
  'settings-web-save': 'Move web UI…',
  // 64 LO.9: the sentence ends at "back:"; the command is a code element after it.
  'settings-web-move-local':
    'This browser is not on the server machine, and on {0} the web UI answers only there. Only a shell on the server can move it back:',
  'settings-web-move-unsaved':
    'The unsaved changes in the other sections of this page are lost.',
  'settings-web-move-confirm': 'Move',
  'settings-web-moving': 'Moving the web UI…',
  'settings-web-moved-title': 'The web UI is moving',
  'settings-web-moved-text':
    'The web service restarts at this address in a few seconds. Open it there and sign in again:',
  'settings-web-moved-back':
    'If it does not answer, run this on the server to move it back:',
  'settings-web-moved-command': 'pai node set web-listen {0}',
  'settings-port-held-instance':
    'The instance {0} listens on this port, and nothing else may share it on any address. Pick another port.',
  'api-gateway-not-installed':
    'The gateway is not installed on this node any more, so it has no address to save.',
  // Brief 36 (NS3b): the System and Gateway pages, read only.
  'nav-settings-system': 'System',
  'settings-system-title': 'System',
  'settings-models-dir-title': 'Models folder',
  'settings-models-dir-intro':
    'The folder downloads go to and the file picker lists (ModelsDir in the [Node] section of manager.ini). Instances do not read it: each model profile names its files by full path.',
  'settings-folder': 'Folder',
  // Brief 65 (NS6c): the models folder's save, its note and its texts.
  'settings-models-dir-save': 'Save folder',
  'settings-models-dir-note':
    'Saving moves no file. Profiles keep loading their files from the old folder, but the file picker stops listing them, and deleting such a profile leaves its files in place.',
  'settings-models-dir-saved':
    "Saved: new downloads go to {0}, and the file picker lists that folder. Nothing restarted. To move the old folder's files, move them on the server, then pick each file's new path in its profile.",
  'settings-models-dir-invalid':
    "{0} is not a full path, or it holds a semicolon or a number sign (#). Write the folder's full path from the root, such as /srv/models, without either.",
  'api-node-models-dir-missing':
    'The folder {0} does not exist on the server, or is not a folder. Create it there, give the instance account read and write access to it, then save again.',
  'api-node-models-dir-no-access':
    'The account {1} cannot list and write {0}, or the folder did not answer in time, so downloads could not land there. Give {1} read and write access to the folder on the server, or choose another folder.',
  'api-node-models-dir-busy':
    'A download is running, and the folder cannot change until it ends. Wait for it, or cancel it in the Download panel of the {0} page, then save again.',
  // Brief 123a (SL123.1): the model files the folder leaves behind.
  'settings-models-dir-outside-one':
    '1 model profile names a model file outside {0}: {1}.',
  'settings-models-dir-outside':
    '{0} model profiles name a model file outside {1}: {2}.',
  // Brief 125 (NS6w-3): the models folder's Windows texts and the command.
  'settings-models-dir-intro-windows':
    'The folder the file picker lists (ModelsDir in the [Node] section of manager.ini). This web UI cannot download models on Windows yet: copy the model files into the folder on the server, then create their profiles. Instances do not read this setting: each model profile names its files by full path.',
  'settings-models-dir-note-windows':
    'Saving moves no file and restarts nothing. Profiles keep the full paths they have and keep loading from the old folder, but the file picker stops listing those files, and deleting such a profile leaves them in place. In a folder the instances can only read, models load, but deleting a profile leaves its files on disk.',
  'settings-models-dir-saved-windows':
    "Saved: the file picker now lists {0}. Nothing restarted. To move the old folder's files, move them on the server, then pick each file's new path in its profile.",
  'settings-models-dir-invalid-windows':
    "{0} is not a full path, or it holds a semicolon or a number sign (#). Write the folder's full path from the drive letter, such as D:\\models, without either.",
  'api-node-models-dir-missing-windows':
    'The folder {0} does not exist on the server, or is not a folder. Create it there, then save again.',
  'api-node-models-dir-not-local':
    '{0} cannot be the models folder. Write the full path of a folder on a fixed drive of the server, such as D:\\models, with no .. in it. Network shares, mapped, removable and optical drives, and drives that keep no file permissions, such as FAT ones, are not accepted.',
  'api-node-models-dir-link':
    '{0} is a link, or passes through one (a junction, a mounted folder or a subst drive). The real folder is {1}: write that path, then save again.',
  'api-node-models-dir-services-no-read':
    'The Windows group ALL SERVICES, which the instances belong to, cannot list and read {0}. On the server, open Command Prompt as administrator, run the command below, then save again. To also let this web UI delete model files there, write M in place of RX in the command.',
  'settings-models-dir-grant-command':
    'icacls {0} /grant "*S-1-5-80-0:(OI)(CI)RX"',
  'settings-models-dir-grant-copy': 'Copy the command',
  'settings-models-dir-grant-selected':
    'Not copied: the command is selected, copy it from there.',
  'settings-gateway-page-intro':
    'The OpenAI-compatible gateway in front of the instances: the service private-ai-gateway, set in gateway.ini.',
  'settings-source': 'Source',
  'settings-gateway-source-manager': "This node's manager",
  // Brief 58 (NS7c): the gateway's on/off Switch and its outcome lines.
  'settings-gateway-hint':
    'On starts the gateway now and at every boot; Off stops it and keeps it stopped.',
  'settings-gateway-turning-on': 'Turning the gateway on…',
  'settings-gateway-turning-off': 'Turning the gateway off…',
  'settings-gateway-turned-on':
    'The gateway is on: it runs now and starts with the system.',
  'settings-gateway-turned-off':
    'The gateway is off: stopped, and it does not start with the system.',
  'settings-gateway-failed':
    'The gateway did not start. Its journal on the server says why (journalctl -u private-ai-gateway). Fix the cause, then switch it off and on again.',
  'settings-gateway-timeout':
    'The gateway did not settle within a minute. This page shows its state as it changes.',
  // Brief 59 (GL.5, GL.6): the status sentence of a settled change seen by the
  // poll, and the note of a failed unit the page did not start.
  'settings-gateway-changed':
    'State changed: the switch is {0}, the gateway is {1}.',
  'settings-gateway-failed-note':
    'The gateway has failed and is not running. Its journal on the server says why (journalctl -u private-ai-gateway). Fix the cause, then switch it off and on again.',
  'settings-gateway-service-failed':
    'The service manager refused to change the gateway. Its journal on the server says why (journalctl -u private-ai-gateway).',
  'settings-gateway-started-by-hand':
    'It was started outside this page: it runs now but does not start with the system.',
  'settings-gateway-stopped-by-hand':
    'It was stopped outside this page: it starts again with the system.',
  // Brief 61 (GK2a): the keys line that pointed at the shell is replaced by
  // the API keys card, so its two keys leave EN with the strings file
  // (61 section 1, decision 1).
  // Brief 68 (GQ5a): the gateway's address moves to Settings > Gateway with the
  // four limits and one Save (the texts of the brief's section 6, GQ5). The
  // four keys the move retires (settings-gateway-intro, -bind-saved-restarting,
  // -bind-saved-stopped, -address-change) leave EN and join App.test.tsx's
  // `removed`, with settings-gateway-save, settings-address and
  // settings-gateway-network, which no code reads after GQ5a1.
  'settings-gateway-settings-title': 'Address and limits',
  'settings-gateway-settings-intro':
    'Where the gateway listens, how many requests it takes on, how long it keeps a conversation on one instance, how it keeps idle connections alive and how it switches between instances. One Save writes them together.',
  'settings-gateway-in-flight': 'Requests in flight',
  'settings-gateway-in-flight-hint':
    'How many requests the gateway relays to the instances at once. The next ones wait in the queue.\nDefault: 32. From 1 to 1024.',
  'settings-gateway-queue-length': 'Queue length',
  'settings-gateway-queue-length-hint':
    'How many requests may wait for a place while all are in flight. A request that finds the queue full is refused at once (429).\nDefault: 256. From 0 to 4096; 0 means no queue.',
  'settings-gateway-queue-off':
    'No queue: a request over the in-flight limit is refused at once.',
  'settings-gateway-queue-wait': 'Queue wait',
  'settings-gateway-queue-wait-hint':
    'How long a request waits for a place before it is refused (429).\nDefault: 30 s. From 1 to 3600 s.',
  'settings-gateway-body-size': 'Body size limit',
  'settings-gateway-body-size-hint':
    'The largest request body the gateway reads; a larger one is refused (413). llama-server itself refuses bodies over 100 MiB, so a limit above 100 only changes which of the two refuses.\nDefault: 32 MiB. From 1 to 1024 MiB.',
  // Brief 75 (GW5d): the fifth limit, typed in minutes.
  'settings-gateway-affinity-ttl': 'Conversation stickiness',
  'settings-gateway-affinity-ttl-hint':
    "How long, after a conversation's last turn, the gateway keeps sending its next turn to the same instance, which still holds its prompt in cache and need not read it again. A longer time keeps more conversations on their instance and holds more of them in memory (at most 4096, the oldest forgotten first). It only matters where two or more instances serve the same model.\nDefault: 60 min (1 hour). From 1 to 1440 min (24 hours).",
  'settings-gateway-affinity-ttl-exact':
    'The file holds {0} s, which is not a whole number of minutes; it is kept unless you change this field.',
  'api-gateway-affinity-ttl-invalid':
    'Enter a whole number of minutes from 1 to 1440 ({0} s was refused).',
  'settings-gateway-unit-requests': 'requests',
  'settings-gateway-memory':
    'Memory for request bodies, at most: {0} ({1} requests of up to {2} MiB each).',
  'settings-gateway-memory-over-ram':
    "Memory for request bodies, at most: {0} ({1} requests of up to {2} MiB each), more than this node's {3} of RAM. Fully loaded, the gateway could be stopped by the system for lack of memory.",
  'settings-gateway-memory-incomplete':
    'Memory for request bodies: shown once Requests in flight and Body size limit hold valid numbers.',
  'settings-gateway-restart-note':
    'The gateway is running: saving restarts it, and requests in progress are cut after 5 seconds.',
  'settings-gateway-settings-save': 'Save gateway settings',
  'settings-gateway-settings-save-restart': 'Save and restart gateway',
  'settings-gateway-settings-saved-restarting':
    'Saved: the gateway is restarting with the new settings.',
  'settings-gateway-settings-saved-stopped':
    'Saved: the gateway is not running; it uses the new settings when it starts.',
  'api-gateway-in-flight-invalid':
    'Enter a whole number from 1 to 1024 ({0} was refused).',
  'api-gateway-queue-length-invalid':
    'Enter a whole number from 0 to 4096 ({0} was refused).',
  'api-gateway-queue-wait-invalid':
    'Enter a whole number of seconds from 1 to 3600 ({0} was refused).',
  'api-gateway-body-size-invalid':
    'Enter a whole number of MiB from 1 to 1024 ({0} was refused).',
  'api-gateway-setting-invalid':
    'The manager could not read the settings sent. Reload the page and try again.',
  'about-title': 'About',
  // Brief 24 (LIC2): the licence and the source on the About page.
  'about-license': 'License',
  'about-license-name': 'GNU AGPL v3 or later',
  'about-source': 'Source code',
  'about-source-link': 'github.com/badbat75/private-ai-framework',
  'about-loading': 'Loading the versions…',
  'about-failed': 'The versions could not be read.',
  'about-version': 'Version',
  'about-version-unknown': 'Unknown',
  'about-backends': 'GPU backends',
  'about-backends-none': 'None, CPU only',
  'about-no-engine':
    'No installed engine was found on this host. An engine package from before this version lists none until it is installed again.',
  'backend-cuda': 'CUDA',
  'backend-rocm': 'ROCm/HIP',
  'backend-vulkan': 'Vulkan',
  // Slice 18 AN5a (fe/briefs/18-about-node-info.md, section 2): the Node info
  // page and the joined OS, driver and Vulkan rows. Brief 34 (NL): the nav
  // entry and the page's title are the host's name, so nav-node and node-title leave.
  'node-loading': "Loading the node's information…",
  'node-failed': "The node's information could not be read.",
  'node-host': 'Host name',
  'system-os': 'Operating system',
  'system-kernel': 'Kernel',
  'node-engines': 'Engines',
  'node-gpus': 'GPUs',
  'node-gpus-none': 'No GPU was found on this node.',
  'node-info-unavailable':
    'The manager did not answer, so the operating system, the kernel and the GPUs are not shown. Reload the page to try again.',
  'node-info-failed':
    'The manager could not read the operating system, the kernel and the GPUs.',
  'node-gpu-title': 'GPU {0}: {1}',
  'node-gpu-title-unnamed': 'GPU {0}',
  'node-gpu-vendor': 'Vendor',
  // Brief 24 (24 A5.1, A10.1): the probe's memory and the page's freshness.
  'node-gpu-memory-device': '{0}: {1}',
  // Brief 79 (NM.2, NM.6, NM.7): the used text of every memory row, the Memory
  // term of a card's block and the one sentence for a failed live read. The
  // retired `node-gpu-memory` ("{0} MiB free of {1} MiB") is gone with them.
  'node-memory-used': '{0} MiB used of {1} MiB',
  'node-gpu-memory-label': 'Memory',
  'node-gpu-memory-probed-read-failed':
    "The cards' memory could not be read live, so these are the engine's probe figures from {0}.",
  'node-gpu-memory-none': "No GPU was found by the engine's probe.",
  'node-gpus-probed': 'As of {0}',
  // Brief 52 (52.3, 52.5 to 52.7): the live reading of each card and the words
  // that say which kind of figure the section shows.
  'node-gpu-memory-probed':
    "Measured by the engine's probe at {0}: not a live reading.",
  'node-gpu-memory-no-source':
    "No live reading: this card's driver does not report its memory.",
  'node-gpu-memory-read-failed': "This card's memory could not be read.",
  'node-gpu-memory-live-failed':
    "The cards' memory could not be read live, so the engine's probe is shown.",
  // Brief 70 (M6, section 2): the node page's Usage section and its history.
  'node-usage-title': 'System',
  // Brief 130 slice B (the node page's tiles, NC130.14 to .28).
  'node-charts-note':
    'Each chart shows the last 5 minutes. Its top edge is 100 %.',
  'node-charts-failed':
    'The charts could not be read. They are tried again every 5 seconds.',
  'node-chart-history': 'history',
  'node-gpu-idle': 'Idle: not measured, so the card can sleep.',
  'node-gpu-use-read-failed': "This card's use could not be read.",
  'node-sensor-pending': 'Not measured yet.',
  'node-temp-failed': 'Temperature not read',
  'node-usage-updated': 'Updated at {0}',
  // Brief 130 slice A (the metric window, NC130.1 to .13).
  'metric-gpu-use': 'Use of {0}',
  'metric-gpu-memory': 'Memory of {0}',
  'metric-temperature': 'Temperature',
  'metric-unknown-title': 'Metric',
  'metric-unknown': 'This address names no metric of this node.',
  'metric-figures-paused':
    'Live updates are off now, so the figures stay still while you read them.',
  'metric-lost':
    'No new figures since {0}: the history could not be read. It is tried again by itself.',
  'metric-session-ended':
    'Your session has ended. Sign in to go on from here; the charts are kept.',
  'node-gpu-use-label': 'Use',
  'node-history-summary-temp': 'Average {0} °C, lowest {1} °C, highest {2} °C.',
  'node-usage-live': 'Live updates',
  'node-usage-live-on': 'On',
  'node-usage-live-off': 'Off',
  'node-usage-cpu': 'CPU load',
  'node-usage-cpu-busy': '{0} % busy',
  'node-usage-cpu-no-baseline':
    'Not measured yet: the load needs two readings a second apart.',
  'node-usage-cpu-failed': 'The CPU load could not be read.',
  'node-usage-ram': 'System memory (RAM)',
  'node-usage-ram-failed': 'The system memory could not be read.',
  'node-usage-gpu-pci': 'GPU at {0}',
  'node-usage-no-sample':
    'No figures yet: the observer service has just started. They appear within a few seconds.',
  'node-usage-probe-loading': "Running the engine's probe…",
  'node-usage-unavailable':
    'Live figures and their history are not available: the observer service did not answer. On Windows there is none yet.',
  'node-usage-failed': 'The live figures could not be read.',
  // Brief 70 part B (MT.14 to MT.27): the node page's Usage history.
  'node-history-range': 'Range',
  'node-history-range-1h': '1 hour',
  'node-history-range-4h': '4 hours',
  'node-history-range-24h': '24 hours',
  'node-history-range-7d': '7 days',
  'node-history-range-30d': '30 days',
  'node-history-loading': 'Reading the history…',
  'node-history-empty':
    'No history for this range yet: the observer keeps it from its first start.',
  'node-history-failed': 'The history could not be read.',
  'node-history-summary-cpu':
    'Average {0} % busy, lowest {1} %, highest {2} %.',
  'node-history-summary-mib':
    'Average {0} MiB used, lowest {1} MiB, highest {2} MiB.',
  'node-history-no-samples': 'No samples in this range.',
  'node-history-figures': 'Figures',
  'node-history-time': 'Time',
  'node-history-min': 'Lowest ({0})',
  'node-history-avg': 'Average ({0})',
  'node-history-max': 'Highest ({0})',
  'node-history-gap': 'No sample until {0}',
  'node-read-at': 'Read at {0}',
  'node-read-again-done': 'Read again at {0}.',
  'node-gpu-pci': 'PCI address',
  'node-gpu-driver': 'Driver',
  'node-driver-in-kernel':
    "(part of the kernel, so its version is the kernel's)",
  'node-driver-none': 'No driver in use',
  'node-gpu-vulkan': 'Vulkan driver',
  'node-vulkan-unreported': 'Not reported by the device',
  'node-vulkan-not-seen': 'Not seen by Vulkan',
  'node-vulkan-none': 'No Vulkan driver installed',
  'node-vulkan-failed': 'Could not be read',
  // Brief 64 LO.2 to LO.4 (the node page's Gateway row).
  'node-gateway': 'Gateway',
  'node-gateway-not-installed': 'Not installed',
  'node-gateway-failed': 'Could not be read',
  'vendor-amd': 'AMD',
  'vendor-nvidia': 'NVIDIA',
  'vendor-intel': 'Intel',
  // Slice 17 U17f (fe/briefs/17-ux-pass.md, section U17f): the one Copy for
  // About and Node info.
  'page-copy': 'Copy this page',
  'page-copied': 'Copied.',
  'page-copy-selected': 'Not copied: the text is selected, copy it from there.',
  // Brief 48, CM7a (fe/briefs/48-downloads-and-file-delete.md, section 2): the
  // create from Hugging Face starts a download.
  'create-download': 'Download and create',
  'create-download-starting': 'Starting the download…',
  'model-profile-hf-download-hint':
    "The repo as owner/name, such as ggml-org/gemma-3-1b-it-GGUF, or its huggingface.co address. Show quants lists its GGUF files: pick one. This node downloads it into its models folder and creates the model profile when the download ends. Gated repos need the Hugging Face account connected on this node's page; private repos cannot be listed.",
  'download-with-mmproj': 'Its vision projector {0} is downloaded with it.',
  'download-with-drafter':
    "Its {0} drafter {1} is downloaded with it and becomes the profile's draft model.",
  // Brief 99.23: amended by the S8d6a brief (the llama.cpp create form shares it).
  'api-download-busy':
    'A download or a preparation is already running on this node. Wait for it to end, or cancel it, then try again.',
  'api-not-on-this-os':
    'Downloads are not available on this operating system yet. Put the model file in the models folder yourself, then create the profile from it.',
  'download-start-unknown':
    'Not confirmed: the manager did not answer in time, so the download may or may not have started. The Download panel above the list shows it if it did.',
  'api-model-profile-download-key':
    'A model profile names files, not downloads. Create a new model profile from Hugging Face to download the model, then pick its file here.',
  'downloads-title': 'Download',
  // Brief 48, CM7b (fe/briefs/48-downloads-and-file-delete.md, section 2): the
  // Download panel on the Models list.
  'download-running': 'Downloading {0} from {1}.',
  'download-progress': '{0} of {1} ({2} %)',
  'download-progress-starting': 'Waiting for the first bytes…',
  'download-cancel': 'Cancel download',
  'download-cancelling': 'Cancelling…',
  'download-cancelled':
    'The download of {0} was cancelled. The part already downloaded is kept: start the same download again to resume it, or discard it.',
  'download-failed': 'The download of {0} failed: {1}',
  'download-failed-unknown': 'The download of {0} failed.',
  'download-failed-next':
    'The part already downloaded is kept: start the same download again to resume it, or discard it.',
  'download-error-not-writable':
    'the instance account cannot write to the models folder. Give it write access on the server machine, then start the download again.',
  'download-error-placed':
    'a downloaded file was not placed where it belongs ({0}), so no model profile was created.',
  'download-error-account':
    'the instance account cannot run downloads: it is missing or is root.',
  'download-error-name-taken':
    'the files are downloaded, but a model profile named {0} was created meanwhile, so none was made. Create one from its model file in the models folder.',
  'download-discard': 'Discard partial download',
  'download-discarding': 'Discarding…',
  'download-discarded': 'The partial download of {0} was discarded.',
  'download-done': '{0} is downloaded and its model profile is created.',
  'download-open': 'Open {0}',
  'download-gone':
    'The node no longer reports the download of {0}: its manager may have restarted. Start the same download again to resume it.',
  'api-download-running':
    'The download is still running: cancel it before discarding it.',
  'download-poll-stopped':
    'Progress is no longer updated: your session has ended. Sign in to follow it again.',
  // Brief 61 (GK2a, the card, the list, the delete): the keys this slice's tests
  // read, as the design brief gives them. Added for the tester (61a).
  'gateway-keys-title': 'API keys',
  'gateway-keys-intro':
    "Every client of the gateway sends one of these keys. A key's text is shown once, when it is created: the list keeps its name, never its text.",
  'gateway-keys-loading': 'Reading the keys…',
  'gateway-keys-failed': 'The keys could not be read.',
  'gateway-keys-empty':
    'No API keys yet. A client needs one to use the gateway: create it with the + below.',
  'gateway-keys-column-name': 'Name',
  'gateway-keys-column-created': 'Created',
  'gateway-keys-column-created-by': 'Created by',
  'gateway-keys-id': 'ID {0}',
  'gateway-keys-created-line': 'Created {0} by {1}',
  'gateway-keys-new': 'New API key',
  'gateway-key-delete-row': 'Delete API key {0}',
  'gateway-key-delete-question':
    'Delete the API key {0} ({1})? Every client that sends it is refused within 5 seconds. This cannot be undone.',
  'gateway-key-deleted': 'The API key {0} was deleted.',
  // Brief 68 (NK4): the keyless warning and the last key's question.
  'settings-gateway-open-network':
    'No API key, and the gateway listens on the network: anyone who reaches its address can use every model, and nothing records who. Create a key, or make the gateway listen on localhost only.',
  'settings-gateway-open-create': 'Create a key',
  'settings-gateway-open-network-off':
    'Switched on, it answers without a key: the node has no API key and the gateway listens on the network.',
  'settings-gateway-open-loopback':
    'Requests need no key: the node has no API key, and the gateway listens on the server machine only.',
  'gateway-key-delete-last-question':
    'Delete the API key {0} ({1})? It is the last one: within 5 seconds the gateway stops asking for a key, and clients that still send this one keep working. This cannot be undone.',
  'gateway-key-delete-last-network':
    "With no key left, anyone who reaches the gateway's address from the network can use every model.",
  'gateway-key-delete-last-loopback':
    'With no key left, any program on the server machine can use every model without a key.',
  'api-api-key-unknown': 'This key was already deleted elsewhere.',
  'api-api-key-record-invalid':
    'The keys file on the server (gateway-keys.ini) is damaged in its {0} field: keys cannot be read or changed until it is repaired there.',
  // Brief 61 GK2b: the create form, the note, the key panel.
  'gateway-key-name': 'Name',
  'gateway-key-name-hint':
    '1 to 64 characters, without ; or #. Name it after the client that will use it.',
  'gateway-key-plain-http':
    "This page is open over plain HTTP from another machine: the new key's text crosses the network unencrypted on its way to your browser.",
  'gateway-key-create-unknown':
    'The manager did not answer in time, so a key may have been made whose text nobody has. If the list shows a key you did not get, delete it.',
  'gateway-key-made-title': 'API key {0} created',
  'gateway-key-made-once':
    'Copy the key now: this is the only time it is shown. Once you press Done, nobody can see it again.',
  'gateway-key-copy': 'Copy API key',
  'gateway-key-copy-selected':
    'Not copied: the key is selected, copy it from there.',
  'gateway-key-done': 'Done',
  'api-api-key-name-invalid':
    'The name is not valid: 1 to 64 characters, without ; or # or a control character.',
  'api-api-keys-full':
    'This node keeps {0} keys at most: delete one, then create the new key.',
  'api-api-key-no-random':
    "The server's random source gave no bytes, so no key was made. Try again.",
  // Brief 133 slice 133b: Settings > Gateway, switching between instances.
  'settings-gateway-switch-title': 'Switching between instances',
  'settings-gateway-switch-intro':
    "When the gateway may stop one instance to start another that a client asked for, and how long clients wait. It concerns only the instances that take turns or start on request (On request, on an instance's page). Changing these restarts nothing: they count within 5 seconds, also for requests already waiting.",
  'settings-gateway-switch-stay': 'Minimum running time',
  'settings-gateway-switch-stay-hint':
    'How long an instance runs, once started, before a request for another may stop it. A longer time means fewer switches and longer waits; with 0 it can be stopped as soon as it has nothing to answer.\nDefault: 2 min. From 0 to 1440 min (24 hours).',
  'settings-gateway-switch-idle': 'Quiet time after the last answer',
  'settings-gateway-switch-idle-hint':
    'How long an instance must have had nothing to answer before it is stopped for another. Raise it if conversations with short pauses lose their instance; the other clients then wait that much longer.\nDefault: 0 s, stopped as soon as it has finished. From 0 to 3600 s (1 hour).',
  'settings-gateway-switch-wait': 'Longest wait for an instance',
  'settings-gateway-switch-wait-hint':
    'How long a request waits for its instance, from its arrival: until the running one has finished, has stopped, and the other has loaded its model. Then its client is told to try again later (503).\nDefault: 15 min. From 1 to 60 min.',
  'settings-gateway-switch-held': 'Requests waiting for an instance',
  'settings-gateway-switch-held-hint':
    'How many requests may wait for an instance to start. One more is refused at once (429). Each keeps its whole body in memory, up to the Body size limit, on top of the memory shown above.\nDefault: 16. From 1 to 256.',
  'settings-gateway-switch-more': 'Rarely changed: failures and time limits',
  'settings-gateway-switch-cooling': 'Pause after a failed start',
  'settings-gateway-switch-cooling-hint':
    'After an instance failed to start for a request, how long before a request may try it again. Until then its clients are refused at once. You can still start it yourself.\nDefault: 10 min. From 1 to 1440 min (24 hours).',
  'settings-gateway-switch-close': 'Last check before a stop',
  'settings-gateway-switch-close-hint':
    'Before an instance is stopped, new requests for it are held while the server checks that it has really finished. If that is not sure within this time, it is not stopped and the server tries again later.\nDefault: 5 s, enough for most. From 5 to 60 s.',
  'settings-gateway-switch-stop': 'Time limit to stop',
  'settings-gateway-switch-stop-hint':
    'How long to wait for the running instance to stop before the switch counts as failed. A stop can take minutes when the instance saves its conversations.\nDefault: 340 s (5 min 40 s). From 340 to 510 s (8 min 30 s).',
  'settings-gateway-switch-start': 'Time limit to start',
  'settings-gateway-switch-start-hint':
    'How long the new instance may take to load its model. Past it the load is stopped and the previous instance starts again, so a model that loads more slowly can never be started by a request.\nDefault: 670 s (11 min 10 s), the longest. From 60 s.',
  'settings-gateway-switch-retry-after': 'Retry advice to clients',
  'settings-gateway-switch-retry-after-hint':
    'When a request is turned away and the server cannot tell when to come back, the client is advised to try again after this time (the Retry-After header). Not every client follows it.\nDefault: 30 s. From 1 to 3600 s (1 hour).',
  'settings-gateway-switch-short-wait':
    'Longer than the longest wait: {0}. A request can then be turned away before its instance starts, and its client has to ask again.',
  'settings-gateway-switch-save-note':
    'Only switching settings changed: saving does not restart the gateway.',
  'settings-gateway-switch-saved':
    'Saved: in use within 5 seconds. Nothing was restarted.',
  'api-gateway-switch-invalid':
    'The server accepts from {0} to {1} ({2} was refused).',
  // Brief 129: the log in a window of its own.
  // Brief 136 section 4, slice SH8a.
  'speeds-title': 'Speeds',
  'speeds-prefill': 'Prefill',
  'speeds-generation': 'Generation',
  'speeds-figure': '{0} tokens/s',
  'speeds-figure-last': 'last {0} tokens/s',
  'speeds-figure-none': 'none in 5 minutes',
  'speeds-live-note':
    'The last 5 minutes, each chart on its own scale. With two requests at once, the speed of one.',
  'speeds-live-none': 'No model wrote text in the last 5 minutes.',
  'speeds-not-yet':
    '{0}: requests sent to its own port are counted from its next start.',
  'speeds-unread':
    'The speeds of {0} are not being recorded: its log does not hold them in the expected form. A setting that logs less (log-disable, log-verbosity) can do this, and so can a new version of the engine.',
  'speeds-live-failed':
    'The speeds could not be read. They are tried again every 5 seconds.',
  'speeds-history': 'Speed history',
  'speeds-history-of': 'speed history, {0}',
  'speeds-title-of': 'Speed of {0}',
  'speeds-all': 'All configurations',
  'speeds-unknown': 'This address names no configuration with a history.',
  'speeds-last-answer': 'last answer {0}',
  'speeds-since': 'recorded since {0}',
  'speeds-not-offered': 'not running now',
  'speeds-list-loading': 'Reading the configurations…',
  'speeds-list-empty':
    'No speed is recorded yet. Each answer is added within 2 minutes.',
  'speeds-unavailable':
    'The speeds are not available: the observer, which records them, does not answer or does not run on this system.',
  'node-history-range-1y': '1 year',
  'speeds-instances': 'Instance',
  'speeds-instances-all': 'All',
  'speeds-length': 'Conversation length',
  'speeds-summary':
    'Average {0} tokens/s, in conversations of {1} tokens on average.',
  'speeds-length-note':
    'Every model is slower in a long conversation: a speed that falls while this line rises is normal.',
  'speeds-column': 'Speed (tokens/s)',
  'speeds-length-column': 'Conversation (tokens)',
  'speeds-gap': 'No answer until {0}',
  'speeds-range-empty': 'No answer in this range. Choose a longer one.',
  'speeds-range-empty-year': 'No answer in the last year.',
  'speeds-empty':
    'No history yet. An answer is added within 2 minutes of its end.',
  'speeds-scope':
    'The speed of one request, up to 2 minutes ago. Every answer of an instance counts, benchmarks and requests sent to its own port too, from its first start after the update that added this. Before it, only the answers that passed through the gateway.',
  'speeds-untimed': 'Answers without timings, not in the charts: {0}.',
  'speeds-changes': 'Changes',
  'speeds-change-settings': 'Settings changed',
  'speeds-change-version': 'Engine version {0}',
  'speeds-changes-scope':
    'Each average covers all the answers from one change to the next, also outside the range shown.',
  'speeds-changes-note':
    'Speeds can differ by a third with nothing changed, and by more when the answers are few. Only a bigger difference, at a similar length, suggests that the change caused it.',
  'speeds-changes-length': 'Length',
  'speeds-change-both': 'Settings changed, engine version {0}',
  'speeds-before': 'Before',
  'speeds-after': 'After',
  'speeds-after-growing': 'After, so far',
  'speeds-answers': '{0} answers',
  'speeds-answers-one': '1 answer',
  'speeds-side-few': 'Too few answers for an average',
  'speeds-side-none': 'no figure',
  'speeds-side-unknown': 'Not recorded',
  'logs-opens-window': '(opens in a new window)',
  'settings-logs-title': 'Logs',
  // Brief 133 slice 133a: Settings > System, the session timeout.
  'settings-session-title': 'Session timeout',
  'settings-session-intro':
    'How long a browser stays signed in without being used. A page left open that only updates itself does not count as use; a log window that follows does, and so does the live traffic window with Live updates on. A change counts at once, for everyone signed in: a shorter time signs out only the browsers already unused for longer.',
  'settings-session-label': 'Sign out after',
  'settings-session-hint':
    'The time starts again at each action in the web UI. When it is over, the next action asks for the password; changes typed in a form are kept while you sign in.\nDefault: 30 min. From 15 to 1440 min (24 hours).\nIn pai: "pai node set session-idle".',
  'settings-default-is': 'default ({0})',
  'settings-session-save': 'Save session timeout',
  'settings-session-saved':
    'Saved: a browser is now signed out after {0} minutes without use.',
  'settings-session-long':
    'More than 60 minutes is for a network you trust: anyone who finds this browser open, or has copied its session, can manage the node for that long.',
  'settings-session-refused':
    'The session timeout in bff.ini ({0}) is not a whole number of minutes from {1} to {2}, so the default is used.',
  'api-session-idle-invalid':
    'Enter a whole number of minutes from {1} to {2} ({0} was refused).',
  'settings-logs-manager': 'Show manager log',
  'settings-logs-web': 'Show web service log',
  'logs-window-unknown': 'Log',
  'logs-count': '{0} of {1}',
  'logs-reconnecting':
    'No new lines since {0}: the connection was lost. It is tried again by itself.',
  'logs-reconnected': 'The connection is back.',
  'logs-follow-paused':
    'Follow is off because you scrolled up. Go to the end of the log to turn it on again.',
  'logs-session-ended':
    'Your session has ended. Sign in to go on from here; the lines are kept.',
  // Brief 71 (LV7 part A): the log screen.
  'logs-title': '{0} log',
  'logs-name-manager': 'Manager',
  'logs-name-web': 'Web service',
  'logs-name-gateway': 'Gateway',
  'logs-name-instance-unknown': 'Instance',
  'logs-intro':
    'What each service writes on this node. Passwords, keys and prompts are never shown.',
  'logs-loading': 'Reading the log…',
  'logs-lines': 'Lines of the {0} log',
  'logs-empty':
    'This log has no lines yet. With Follow on, new ones appear here as they are written.',
  'logs-truncated':
    'Older lines could not be read in time: the log starts later than it should here.',
  'logs-failed': 'The log could not be read.',
  'api-log-unavailable':
    'The log reader of this node did not answer. It starts with the manager; if the manager runs, restart it.',
  'api-log-unknown': 'This log is not kept on this node.',
  // Brief 71 (LV7 part B): the filter and Download.
  'logs-filter-label': 'Filter lines',
  'logs-filter-clear': 'Clear filter',
  'logs-filter-count': 'Lines shown: {0} of {1}.',
  'logs-no-match': 'No line matches the filter.',
  'logs-download': 'Download',
  'logs-download-pending': 'Preparing…',
  'logs-download-done': 'Download started: {0}.',
  'logs-download-filter-note':
    'Saves the whole log, up to 10\u00a0000 lines or 5 MiB, not only the lines shown.',
  'logs-download-failed': 'The log could not be downloaded. Try again.',
  // Brief 71 part C (LG.21 to LG.33): Follow.
  'logs-dropped':
    'Older lines are no longer shown here. The downloaded log goes further back.',
  'api-log-streams-full':
    'Too many logs are being followed at once. Close another log window: this one then starts by itself.',
  'logs-follow': 'Follow',
  'logs-follow-on': 'On',
  'logs-follow-off': 'Off',
  'logs-follow-started': 'Following: new lines appear at the end.',
  'logs-follow-stopped': 'Not following.',
  'logs-gap':
    'Some lines were skipped here. The downloaded log has them, unless it starts later.',
  'logs-jump': 'Jump to newest',
  'logs-jump-count': '{0} new',
  'instance-show-log': 'Show log',
  // Brief 77 (fe/briefs/77-gateway-keepalive.md), slice KA2a: the keepalive
  // fields of Settings > Gateway, the words of section 5 as the strings file
  // holds them. KA3 (the designer's review of brief 77) shortens the interval
  // and count labels to the `pai node show` wording (cli.toml,
  // node-show-gateway-keepalive-interval and -count); the hints keep the word
  // probe. The `1a strings` red names the two keys until the strings file
  // carries them.
  'settings-gateway-keepalive': 'Keepalive',
  'settings-gateway-keepalive-hint':
    'Sends a small probe on a connection that has been silent for a while, so a firewall or NAT between a client and the gateway, or between the gateway and an instance, does not forget the connection during a long silence, such as a long prompt being read. It also notices a client or instance that vanished without closing the connection, and frees its place. It applies to client and instance connections alike. A proxy that ends the connection (an HTTP reverse proxy) has its own idle timeout, which these probes do not reset.\nOff sends no probe; the three figures below are kept for when it is on again.\nDefault: on.',
  'settings-gateway-keepalive-on': 'On',
  'settings-gateway-keepalive-idle': 'Keepalive idle time',
  'settings-gateway-keepalive-idle-hint':
    'How long a connection stays silent before the first probe. Keep it below the shortest idle timeout of the firewalls and NATs on the path. A shorter time sends more probes, each a few bytes.\nDefault: 30 s. From 10 to 7200 s.',
  'settings-gateway-keepalive-interval': 'Keepalive interval',
  'settings-gateway-keepalive-interval-hint':
    'How long to wait for an answer to a probe before sending the next one.\nDefault: 10 s. From 1 to 300 s.',
  'settings-gateway-keepalive-count': 'Keepalive count',
  'settings-gateway-keepalive-count-hint':
    'How many probes in a row may go unanswered before the connection is closed. 1 closes it on a single lost probe, which a busy network can cause; 3 or more is safer.\nDefault: 3. From 1 to 127.',
  'settings-gateway-unit-probes': 'probes',
  // Brief 77, slice KA2c: the derived keepalive line of section 5 and the new
  // intro text above. They are not in `en_US.json` yet: the `1a strings` red is
  // the coder's signal to add them there, and to bring the two file pins of the
  // old intro (68 GQ5c in SettingsGatewayLimits68.test.tsx, 75 AT.10 in
  // SettingsGatewayTtl75.test.tsx) along.
  'settings-gateway-keepalive-time':
    'A client or instance that vanished without closing is noticed about {0} s after its last byte (idle time + interval x count).',
  'settings-gateway-keepalive-time-incomplete':
    'How soon a vanished client or instance is noticed: shown once the three keepalive figures hold valid numbers.',
  'settings-gateway-keepalive-time-off':
    'Keepalive is off: a client or instance that vanished without closing is noticed only when a write to it fails, or after an hour with no byte.',
  // Brief 77, slice KA2b: the four 422 refusal texts of section 5, the English
  // the brief gives. They are not in `en_US.json` yet: the `1a strings` red is
  // the coder's signal to add them there.
  'api-gateway-keepalive-invalid': 'Keepalive is on or off ({0} was refused).',
  'api-gateway-keepalive-idle-invalid':
    'Enter a whole number of seconds from 10 to 7200 ({0} was refused).',
  'api-gateway-keepalive-interval-invalid':
    'Enter a whole number of seconds from 1 to 300 ({0} was refused).',
  'api-gateway-keepalive-count-invalid':
    'Enter a whole number of probes from 1 to 127 ({0} was refused).',
  // Brief 98d (S7wd, fe/briefs/98d-strata-configuration.md section 4): the Strata
  // configuration page and the one-model rule.
  'entry-strata-intro':
    "This sets how Strata runs the model here: GPUs, context, memory and cache. The model's files and sampling are in the linked model profile.",
  'instance-profile-strata-one-model':
    'A Strata instance serves one model, so only one configuration of this profile can be on at a time.',
  'strata-one-model-tip':
    '{0} is on. Switch it off first to switch this one on.',
  'instance-profile-strata-added-off':
    '{0} was added switched off, because {1} is on. Switch {1} off, then {0} on, to serve it.',
  'api-strata-one-model':
    'A Strata instance serves one model: switch off the configuration that is on before switching another on.',
  'api-strata-spec-needs-prefill':
    'This configuration needs a Prompt chunk, because its model profile sets a Draft window.',
  'api-strata-spec-needs-prefill-in':
    'The configuration {0} has no Prompt chunk, which a Draft window needs: set it there first, or leave Draft window at default.',
  'strata-entry-placement': 'Placement',
  'strata-entry-gpu': 'GPUs',
  // Brief 109 (SG109): the GPUs as checkboxes, the layer split and the expert cache sliders.
  'strata-entry-gpu-hint':
    "The cards this model runs on. With two or more checked, Strata splits the model's layers between them in the order shown: the first card takes the first layers, the last one runs the output and the draft layer.\ndefault = one card, the first that can run the model.\nKey: gpu",
  'strata-entry-gpu-default':
    'No card checked: Strata runs the model on one card, the first one that can run it.',
  'strata-entry-card': 'Card {0}',
  'strata-entry-card-first': 'first layers',
  'strata-entry-card-last': 'output and draft layer',
  'strata-entry-gpu-unreadable':
    'The file holds gpu = {0}, which is not a list of card numbers. Check the cards to replace it.',
  'strata-entry-layer-split': 'Layer split',
  'strata-entry-layer-split-hint':
    "Where each later card's layers start.\ndefault = Strata places the layers by each card's free memory when it starts, and may put the fastest card last.\nKey: layer-split",
  'strata-entry-split-first': 'First layer on card {0}',
  'strata-entry-split-line': 'Card {0}: layers {1}-{2} ({3})',
  'strata-entry-split-valuetext':
    '{0}: card {1} layers {2} to {3}, card {4} from {0}',
  'strata-entry-split-auto': 'Strata chooses when it starts',
  'strata-entry-split-no-count':
    "The model's layer count is not known, so there is no slider: type the first layer of each later card.",
  'strata-entry-split-rising':
    'Each number must be 2 or more and larger than the one before it.',
  'strata-entry-split-unreadable':
    'The file holds layer-split = {0}, which does not fit these cards: Strata would refuse it. Move a slider to replace it.',
  'strata-entry-replicas': 'Replicas',
  'strata-entry-replicas-hint':
    "Data-parallel replicas of the model.\ndefault = off, per Strata's Terminal.\nKey: replicas",
  'strata-entry-memory': 'Context and memory',
  'strata-entry-context': 'Context size',
  'strata-entry-context-hint':
    "The largest context the engine holds, in tokens.\ndefault = 4096 (the engine's own).\nKey: max-context (flag --max-context)",
  'strata-entry-kv': 'KV cache format',
  'strata-entry-kv-hint':
    "The format of the KV cache: int8, q4_0, k8v4 or fp16.\ndefault = fp16 (the engine's own); Strata's Terminal writes int8 when it sets a model up.\nKey: kv (flag --kv)",
  'strata-entry-prefill': 'Prompt chunk',
  'strata-entry-prefill-hint':
    'How many prompt tokens are read at a time: a number, auto, auto:16384 or auto:32768.\ndefault = the engine decides; Strata states no value.\nKey: prefill (flag --prefill)',
  'strata-entry-expert-cache': 'Expert cache',
  'strata-entry-expert-cache-hint':
    "How many experts the card keeps, counted over every layer, or auto: what is left of the card's memory after everything else. More is faster and takes more graphics memory.\ndefault = 0, no expert cache (the engine's own).\nKey: expert-cache (flag --expert-cache)",
  'strata-entry-expert-none': "0: no expert cache, Strata's default",
  'strata-entry-expert-valuetext': '{0} of {1} experts',
  'strata-entry-expert-auto': 'auto: Strata sizes it when it starts',
  'strata-entry-reserve': 'Card memory kept free',
  'strata-entry-reserve-hint':
    "Memory left unused on each card, in MiB, for the system and the engine's working buffers.\ndefault = 700 MiB, per Strata's Terminal (the engine states no value); the framework also writes 700 when the picture reader shares the card.\nKey: vram-reserve-mib (flag --vram-reserve-mib)",
  'strata-entry-conv-mib': 'Conversation cache size',
  'strata-entry-conv-mib-hint':
    "The size of the engine's conversation cache, in RAM, in MiB.\ndefault = 40% of the RAM free after the model loads, at most 8192 (the engine's own); on a computer with much RAM, Strata's Terminal passes a larger budget. 0 = off.\nKey: conversation-cache-mib (flag --conversation-cache-mib)",
  'strata-entry-conv-slots': 'Conversation cache slots',
  'strata-entry-conv-slots-hint':
    "How many conversation snapshots the cache holds.\ndefault = 4 (the engine's own).\nKey: conversation-cache-slots (flag --conversation-cache-slots)",
  'strata-entry-mmap': 'Read experts from the file',
  'strata-entry-mmap-hint':
    "Read the experts from the model file as needed, instead of loading them into RAM.\ndefault = off (the engine's own): the experts are loaded into RAM, and read from the file when RAM is short. on = read them from the file. off = load them into RAM.\nKey: mmap-experts (flag --mmap-experts)",
  'strata-entry-vision': 'Picture reader',
  'strata-entry-vision-label': 'Run the picture reader on',
  'strata-vision-off': 'off',
  'strata-vision-cpu': 'the CPU',
  'strata-vision-gpu': 'the GPU',
  'strata-entry-vision-hint':
    "Lets the model read pictures with a separate reader process. Needs the picture projector file set in the model profile.\ndefault = off, the framework's.\nKey: vision",
  'strata-entry-vision-needs':
    'Set the picture projector in the model profile first.',
  'strata-entry-adaptive': 'Adaptive experts',
  'strata-entry-adapt-every': 'Rebalance every',
  'strata-entry-adapt-every-hint':
    "How often the engine re-balances which experts stay on the card, in steps; the engine's tuner uses 1 to 4.\ndefault = the engine's own rule, per Strata's Terminal.\nKey: adapt-every (flag --adapt-every)",
  'strata-entry-adapt-swaps': 'Swaps per rebalance',
  'strata-entry-adapt-swaps-hint':
    "How many experts it may swap each time; the engine's tuner uses 80 to 160.\ndefault = the engine's own rule, per Strata's Terminal.\nKey: adapt-swaps (flag --adapt-swaps)",
  'api-strata-gpu-list':
    'gpu = `{0}` is not a comma list of card numbers, such as 0,1.',
  // Brief 99 (S8d6a, fe/briefs/99-strata-prepare.md section C): the strings of the
  // prepare card and its refusals, the proposed English as the brief gives it.
  'prepare-group-ready': 'Ready for Strata',
  'prepare-group-prepare': 'Prepare for Strata, from llama.cpp',
  'prepare-cannot-start':
    'Strata cannot prepare this model: its scan found no usable build.',
  'prepare-saved-note': 'Strata scans the saved file of this profile.',
  'prepare-title': 'Prepare {0} for Strata',
  'prepare-scanning': 'Scanning {0} with Strata…',
  'prepare-scanned': 'Strata found {0} to prepare.',
  'prepare-scanned-outside': 'Strata found {0}, a build outside its catalog.',
  // Brief 116 (CL116.7, CL116.8): the notice names no builds; the scan's catalog does.
  'prepare-outside-catalog':
    'Strata prepares only the builds in its catalog, and this file is not one of them, so Strata cannot prepare it.',
  'prepare-outside-catalog-list': "The builds in Strata's catalog:",
  'prepare-outside-catalog-next-none':
    'Download a build Strata supports with the llama.cpp download on the Model profiles page, then prepare that model profile.',
  // Brief 116 (CL116.3): the model page's unknown-architecture notice.
  'model-profile-arch-unknown':
    "The installed llama.cpp does not know this model's architecture, {0}, so it cannot load this model.",
  'model-profile-arch-unknown-next':
    'Update llama.cpp to a release that supports it, or choose another model file in the Assets card.',
  'prepare-outside-catalog-next':
    'Download one of those builds with the llama.cpp download on the Model profiles page, then prepare that model profile.',
  'prepare-scanned-many': 'Strata found {0} models in this file. Choose one.',
  'prepare-nothing': 'Strata found no model in this file.',
  'prepare-scan-again': 'Scan again',
  'prepare-build-legend': 'Model to prepare',
  'prepare-custom':
    'Strata has no known recipe for this fine-tune: it is prepared as a custom model.',
  'prepare-found': 'Found',
  'prepare-role-model': 'Model',
  'prepare-role-shard1': 'Model, part 1',
  'prepare-role-shard2': 'Model, part 2',
  'prepare-role-ple': 'Embedding table',
  'prepare-role-mtp': 'Draft layer (MTP)',
  'prepare-role-vision': 'Picture reader',
  'prepare-missing': 'Strata needs {0} file(s) this model does not have yet:',
  'prepare-missing-item': '{0}, {1}',
  'prepare-size-unknown': 'size unknown',
  'prepare-missing-next':
    'Download the missing files with the llama.cpp download on the Model profiles page, then scan again.',
  'prepare-models-link': 'Model profiles',
  'prepare-mtp': 'Build the draft layer (faster answers)',
  'prepare-mtp-hint':
    "Strata fetches the draft layer's weights from Hugging Face, {0}, and builds a draft layer on this node. Off prepares the model without it.",
  'prepare-vision': 'Include the picture reader',
  'prepare-vision-hint':
    'Lets the model read pictures. Uses the picture reader file found next to the model.',
  'prepare-vision-none': 'No picture reader file was found next to this model.',
  'prepare-writes':
    "About {0} will be written to this node's models folder for Strata.",
  'prepare-writes-what': 'Strata makes these files from it: {0}.',
  'prepare-writes-what-one': 'Strata makes this file from it: {0}.',
  'prepare-file-meta': '{0} \u00b7 {1}',
  'prepare-adds-to':
    'When it is ready it is added to {0} as a configuration: switched on if nothing in {0} is on, otherwise off.',
  'prepare-adds-to-none':
    "When it is ready, add it to a Strata instance profile from that profile's page.",
  'prepare-start': 'Prepare',
  'prepare-starting': 'Starting…',
  'prepare-start-unknown':
    'Not confirmed: the manager did not answer in time, so the preparing may or may not have started. The panel above shows it if it did.',
  'api-strata-build-unknown':
    'The model was scanned again and no longer matches the one you chose. Scan again, then prepare.',
  'api-strata-instance-profile-unknown':
    'Strata has no instance profile {0}: nothing was prepared.',
  'api-strata-files-missing':
    'A file Strata needs is missing, so nothing was prepared. Scan again to see which.',
  'api-strata-profile-no-model':
    'The model profile {0} names no model file, so Strata cannot scan it. Pick its model file on its page first.',
  'api-strata-backend-ambiguous':
    'More than one Strata backend is installed ({0}), so the scan cannot choose one.',
  'api-strata-model-path-bad':
    'The model file `{0}` is not an absolute path, so Strata cannot scan it.',
  'api-strata-scan-nothing':
    'Strata found no model to prepare in this file: {0}',
  'api-strata-scan-failed':
    "Strata's scan gave no usable answer, because {0}. Scan again, or update Strata.",
  'strata-scan-why-exit': 'it exited with code {0}',
  'strata-scan-why-signal': 'it was ended by a signal',
  'strata-scan-why-answer': 'its answer is not in the form this node reads',
  'strata-scan-why-cap': 'its answer is too long',
  'strata-scan-why-bound': 'it did not finish in time',
  'strata-scan-why-start': 'it could not be started',
  'strata-scan-why-unsafe':
    'its working folder would be made where a link or a folder of another owner sits',
  'strata-scan-why-rollback':
    "a write failed and the model list could not be restored: check Strata's model profiles",
  'prepare-panel-title': 'Preparing for Strata',
  // Brief 99 (S8d6b, fe/briefs/99-strata-prepare.md section B): the progress row,
  // cancel, discard, failed, done and gone of a Strata prepare, the brief's English.
  'prepare-running': 'Preparing {0} for Strata.',
  'prepare-phase': 'Now: {0}',
  'prepare-starting-line': 'Strata is starting…',
  'prepare-cancel': 'Cancel preparing',
  'prepare-cancelling': 'Cancelling…',
  'prepare-cancelled':
    'Preparing {0} was cancelled. The files already fetched are kept: prepare it again to resume, or discard them.',
  'prepare-discard': 'Discard partial files',
  'prepare-discarding': 'Discarding…',
  'prepare-discarded': 'The partial files of {0} were discarded.',
  'prepare-failed': 'Preparing {0} failed: {1}',
  'prepare-failed-unknown': 'Preparing {0} failed.',
  'prepare-failed-next':
    'The files already fetched are kept: prepare it again to resume them, or discard them.',
  'prepare-done': '{0} is prepared for Strata.',
  'prepare-open-profile': 'Open {0}',
  'prepare-done-shadow': 'Added to {0} as {1}.',
  // Brief 99b (S8d8b, fe/briefs/99b-strata-delete-copy.md, 99b.10 and 99b.12).
  'prepare-copy-reading': 'Checking the llama.cpp copy of {0}…',
  'prepare-copy-offer':
    'Strata no longer needs the llama.cpp model file of {0}. Deleting it frees up to {1}.',
  'prepare-copy-delete': 'Delete the llama.cpp copy',
  'prepare-copy-blocked':
    'The llama.cpp copy cannot be deleted yet: {0} still lists {1}. Remove it from there first.',
  'prepare-copy-kept': 'The llama.cpp copy stays: {0}',
  'prepare-copy-question':
    'Delete the llama.cpp model profile {0} and its model file, up to {1}? {0} will then run only on Strata.',
  'prepare-copy-undone': 'This cannot be undone.',
  'download-dismiss': 'Dismiss',
  'prepare-copy-also-kept': 'Also kept on disk: {0}.',
  'prepare-copy-deleted': 'The llama.cpp copy of {0} was deleted. {1} freed.',
  'prepare-copy-strata-kept': 'Kept, because Strata uses them: {0}.',
  'prepare-copy-gone': 'The llama.cpp copy of {0} is already gone.',
  'model-profile-strata-kept':
    'Kept, because a Strata model profile uses them: {0}.',
  'prepare-gone':
    'The node no longer reports preparing {0}: its manager may have restarted. Prepare it again to resume.',
  'api-strata-discard-unsafe':
    'The partial files are not removed: their folder is a link or nested too deep to remove safely. The row stays listed.',
  // Brief 121, NB8c (section 6): the engine actions.
  'prepare-open-add': 'Add to Strata',
  'prepare-adds-form':
    'When it is ready, {0} can be served by Strata too, under the same name.',
  'model-profile-engines': 'Engines',
  'model-profile-remove-form': 'Remove from {0}',
  'model-profile-remove-form-in-use':
    'Configurations in {0} serve it on this engine: remove them there first.',
  'model-profile-remove-form-unsaved': 'Save or discard your changes first.',
  'model-profile-remove-form-question-llama':
    "Remove {0} from {1}? Its {1} settings are deleted and cannot be added back to this profile; the shared settings and the other engine's stay. Its files stay in the models folder.",
  'model-profile-remove-form-unknown':
    'Not confirmed: the manager did not answer in time. If {0} is still on {1}, its part is still shown below.',
  'model-profile-remove-form-question':
    "Remove {0} from {1}? Its {1} settings are deleted; the shared settings and the other engine's stay. Its files stay in the models folder.",
  'model-profile-remove-form-verb': 'Remove',
  'model-profile-form-removed': '{0} was removed from {1}.',
  'api-model-profile-form-assigned':
    '{0} has configurations in {1} on this engine, so it cannot be removed from it. Remove each configuration from its instance profile first.',
  'api-strata-form-exists': '{0} is already on Strata.',
  // Brief 128 (fe/briefs/128-change-configuration-model.md, section 4).
  'instance-profile-entry-model-hint':
    'The model this configuration runs. Changing it keeps the name, the settings and the place in the list.',
  'instance-profile-entry-model-listed':
    'Only model profiles with settings for {0} are listed.',
  'instance-profile-entry-model-unread':
    '{0} could not be read, so the model is unchanged. Choose it again to retry.',
  'instance-profile-entry-model-kept':
    'Kept from {0}, so check that they suit {1}: {2}.',
  'instance-profile-entry-model-dropped':
    '{0} does not take these settings, so Save removes them: {1}.',
  'instance-profile-entry-model-layers':
    'The new model has {0} layers; the old one has {1}.',
  'instance-profile-entry-model-dropped-next':
    'The new model does not take these settings, so Save removes them: {0}.',
  'instance-profile-entry-name-other-model':
    'Clients that ask for {0} will get {1} instead of {2}. To avoid that, change the name here.',
  'strata-entry-learn': 'Learning the expert profile',
  'strata-shape-removed':
    'The {0} program does not take this setting: Save removes it.',
  'strata-shape-kv-reset':
    'The {0} program does not take the format {1}: Save goes back to the default. Or choose one of its formats.',
  'strata-entry-vision-no-file':
    '{0} has no picture projector file. Turn the picture reader off, or choose another model profile.',
  'unfit-bar-model':
    'Not applied to: {0}. The model served until now stays, even after a restart; the reason is under Model profile.',
  'api-no-model-profile-for-engine':
    'This model profile was deleted, or has no settings for {0}. Choose another one.',
  'instance-profile-models-load-failed':
    'The model profiles could not be read.',
  'api-strata-expert-profile-save-twice':
    'This configuration learns the expert profile, and {0} writes it too (expert-profile-save): only one may. Remove that setting from the model profile, or choose another one.',
}

/** The brief's English of `key`, `{N}` filled by position; a typo throws. */
export function en(key: string, ...args: string[]): string {
  const text = EN[key]
  if (text === undefined) throw new Error(`no English for ${key} in the test`)
  return text.replace(
    /\{(\d+)\}/g,
    (whole, n: string) => args[Number(n)] ?? whole,
  )
}

/** The reply's `user`, no role: the words the banner must stop showing (criterion 4). */
export const ROLE_WORDS = ['Administrator', 'User']

/** The id a create answers by default (28 V2e): the body's `id`, else its `name`. */
function createdId(body: unknown): string {
  const b = (body ?? {}) as { id?: string; name?: string }
  return b.id ?? b.name ?? ''
}

export function reply(status: number, body?: unknown): Response {
  if (status === 204) return new Response(null, { status })
  const text = typeof body === 'string' ? body : JSON.stringify(body)
  return new Response(text, {
    status,
    headers: { 'Content-Type': 'application/json' },
  })
}

/** A reply the test settles itself: `promise` waits for `resolve`. */
export function deferred(): {
  promise: Promise<Response>
  resolve: (r: Response) => void
} {
  let resolve: (r: Response) => void = () => {}
  const promise = new Promise<Response>((r) => {
    resolve = r
  })
  return { promise, resolve }
}

/**
 * A reply held like `deferred()`, that also behaves as fetch does when its
 * request is aborted: it rejects with the signal's `reason` (1c.47e).
 * `answer` is passed to the fake bff (it receives the fetch `init`);
 * `signals` holds the signal of each request it answered, in order.
 */
export function held(): {
  answer: (init?: RequestInit) => Promise<Response>
  resolve: (r: Response) => void
  signals: (AbortSignal | undefined)[]
} {
  const signals: (AbortSignal | undefined)[] = []
  // One Response per reader: a body is good once, and the same held read is
  // answered to every reader of it (the shell reads the host and so does the
  // page on screen, 18 AN.15). The clones are taken as the reply is handed
  // over, before anybody reads the body.
  const twins: Response[] = []
  let readers = 0
  let settle: (r: Response) => void = () => {}
  const replied = new Promise<Response>((r) => {
    settle = r
  })
  return {
    signals,
    answer(init?: RequestInit) {
      const signal = init?.signal ?? undefined
      signals.push(signal)
      readers += 1
      return new Promise<Response>((resolve, reject) => {
        if (signal?.aborted) {
          reject(signal.reason)
          return
        }
        signal?.addEventListener('abort', () => reject(signal.reason), {
          once: true,
        })
        void replied.then((r) => resolve(twins.pop() ?? r))
      })
    },
    resolve: (r) => {
      for (let i = 1; i < readers; i++) twins.push(r.clone())
      settle(r)
    },
  }
}

/**
 * One instance as /api/instances lists it. Brief 12 (slice T1): `port` is the
 * port it listens on (0 when the manager has none), `tags` the union of the
 * server profile's tags and its own, `instanceTags` the ones its page edits.
 * Brief 13 (13 N.1): `boot` is that instance's start at boot, `null` when the
 * manager's read of that one failed; the tile shows a row only for a boolean.
 * Brief 20 (20 N.2): `serverProfile` is the name of the server profile the
 * record carries, `null` when it names none; the nav's link shows it, the tile
 * does not. The default fixtures leave it out on purpose: every test that finds
 * an instance link by the name `default` (1a.4) stays green, and a test that
 * wants the profile writes it.
 * A real answer can leave any of them out or spell it badly: the page reads
 * them forgivingly.
 */
export type Instance = {
  id: string
  engine: string
  state: string
  port?: number
  tags?: string[]
  instanceTags?: string[]
  boot?: boolean | null | string | number
  serverProfile?: string | null | number
  /** The label the user gave the instance (brief 16, 16 17f.1), `null` when it
   * has none. The default fixtures leave it out, as they leave `port`: the name
   * is then the id, so every test that finds an instance link by the name
   * `default` stays green. */
  label?: string | null | number
  /** Whether the record lets the instance be removed (brief 16, 16 17c.6a):
   * the instance page offers Remove only when this is `true`. The default
   * fixtures leave it out, as they leave `serverProfile` and `label`: no test
   * that has not asked for the verb sees it, and a test that wants Remove
   * writes it. */
  removable?: boolean | string | number
  /** The instance profile its record runs (brief 26, 26.13 and IP4d): the name
   * the instance page's instance profile section links, `null` when the record
   * names none. The default fixtures leave it out, as they leave
   * `serverProfile`. */
  instanceProfile?: string | null | number
  /** The host its record listens on (brief 26, 26.14), `null` when the record
   * sets none: the page's address field is then empty. The default fixtures
   * leave it out. */
  hostname?: string | null | number
  /** The Bind choice of the record (brief 66 P1): `all`, a canonical list
   * such as `localhost, eno1`, or `""` for an earlier address the manager did
   * not convert (then `hostname` says it). The default fixtures leave it out. */
  bind?: string | null
  /** Whether the manager draws the port (brief 66 P1). */
  dynamicPort?: boolean
  /** Brief 127: the group's word, the Start on request mark (`null` when not
   * read) and the switch in progress. The default fixtures leave them out. */
  group?: string | null
  startOnRequest?: boolean | null | string
  switching?: unknown
  /** The URLs the record's bind answers on (brief 66 P2). */
  urls?: string[]
  /** Whether the settings the list answers for this instance have applied
   * (brief 30 N1.2): `false` is unfit. The default fixtures leave it out. */
  converged?: boolean | string | null | number
  /** Why the instance has not converged (brief 30 N1.2): `{key, args}`, or
   * `null` when the manager names no reason. The default fixtures leave it out. */
  reason?: unknown
}

/**
 * The name 16 17f.1 gives an item: its label when it is a non-empty string,
 * else `instance-name-auto` with the engine and the port when the port is above
 * 0, else the id. A port that is not a number is unread, as the tile's Port row
 * reads it (12 T1.3). The tests build the accessible name of a link, a tile or
 * the instance page's `h1` with it, so they do not restate the rule.
 */
export const instanceName = (item: {
  id: string
  engine: string
  port?: number | string
  label?: string | null | number
}): string =>
  typeof item.label === 'string' && item.label !== ''
    ? item.label
    : typeof item.port === 'number' && item.port > 0
      ? en('instance-name-auto', item.engine, String(item.port))
      : en('instance-unnamed')

// Brief 28 (V2c.1): an instance with no label and no port is named instance-unnamed,
// so the shared fixtures carry a label equal to their id: their pages and tiles
// keep the names the tests look for.
export const INSTANCES: Instance[] = [
  {
    id: 'default',
    engine: 'llama.cpp',
    state: 'active',
    label: 'default',
    bind: 'all',
    dynamicPort: false,
    urls: [],
  },
  {
    id: 'coder',
    engine: 'llama.cpp',
    state: 'inactive',
    label: 'coder',
    bind: 'all',
    dynamicPort: false,
    urls: [],
  },
]

/**
 * One GPU backend package as GET /api/node lists it (fe/briefs/13-node-about.md
 * section 0): the package suffix, and the package's version, `null` when its
 * version file is empty.
 */
export type NodeBackend = { name: string; version: string | null }

/** One installed engine: its id, its package version, its backends. */
export type NodeEngine = {
  engine: string
  version: string | null
  backends?: NodeBackend[]
}

/** What GET /api/node answers: the host, the framework's version, the engines. */
export type NodeInfo = {
  name: string
  api: string
  version: string | null
  engines: NodeEngine[]
}

/** The operating system as brief 18 section 0 sends it: three texts, each a
 * string or null. */
export type NodeOs = {
  name: string | null
  version: string | null
  kernel: string | null
}

/** A GPU row's Vulkan driver: its driver and its info, each a string or null. */
export type NodeGpuVulkan = { driver: string | null; info: string | null }

/** One GPU row of brief 18 section 0, in the bus order of the reply. */
export type NodeGpu = {
  pci: string | null
  vendor: string | null
  name: string | null
  driver: string | null
  version: string | null
  vulkan: NodeGpuVulkan | null
}

/** What brief 18 (AN4, not built yet) adds to today's reply: the operating
 * system, the Vulkan answer, the GPUs, and the `nodeInfo` key the bff sends
 * when the manager did not answer. */
export type NodeExtra = {
  os?: NodeOs | null
  vulkan?: 'ok' | 'none' | 'failed' | null
  gpus?: NodeGpu[] | null
  nodeInfo?: { key: string; args: unknown[] } | null
}

/** The three GPUs of brief 18 section 7, the same rows `fe/ux/stub.py` sends. */
export const GPUS: NodeGpu[] = [
  {
    pci: '0000:03:00.0',
    vendor: '1002',
    name: 'AMD Radeon AI PRO R9700',
    driver: 'amdgpu',
    version: '7.1.9.31600000',
    vulkan: { driver: 'radv', info: 'Mesa 25.2.0' },
  },
  {
    pci: '0000:0a:00.0',
    vendor: '10de',
    name: 'NVIDIA GeForce RTX 5090',
    driver: 'nvidia',
    version: '580.95.05',
    vulkan: { driver: 'NVIDIA', info: '580.95.05' },
  },
  {
    pci: '0000:0f:00.0',
    vendor: '8086',
    name: 'Intel Arc B580',
    driver: 'xe',
    version: null,
    vulkan: null,
  },
]

/** The operating system of brief 18 section 0. */
export const OS: NodeOs = {
  name: 'Ubuntu',
  version: '26.04',
  kernel: '7.0.0-43-generic',
}

/** The reply of fe/briefs/13-node-about.md section 0, with brief 18's `os`,
 * `vulkan` and three `gpus`: the whole host, as the Node info page reads it. */
export const NODE: NodeInfo & NodeExtra = {
  name: 'gpu-box',
  api: '/api',
  version: '2.99.1',
  engines: [
    {
      engine: 'llama.cpp',
      version: '1:1.0.0+pai2',
      backends: [
        { name: 'cuda', version: '13.5.0+nccl.2.32.3' },
        { name: 'rocm', version: '10.1.0' },
        { name: 'vulkan', version: '1.4.363.1' },
      ],
    },
  ],
  os: OS,
  vulkan: 'ok',
  gpus: GPUS,
}

/** What GET /api/version answers (brief 18 section 0, as amended after its
 * section 9): the framework's version, the host name the bff reads for the
 * shell (AN.15), and the operating system. */
export type VersionBody = {
  version: string | null
  name?: string | null
  os?: NodeOs | null
}

/** The reply of brief 18 section 0, without `name`: the fake's default answers
 * no host name, so every test that finds the nav's fallback label "Instances"
 * (13 N.4) stays green. A test that wants the host writes
 * `{ ...VERSION, name: NODE.name }`. */
export const VERSION: VersionBody = { version: '2.99.1', os: OS }

/** The same reply carrying the host: what the shell reads (AN.15). Its name is
 *  a plain string, so a test can look for it by name. */
export const VERSION_HOST: VersionBody & { name: string } = {
  ...VERSION,
  name: NODE.name,
}

/**
 * Every way the shell's one host read (GET /api/version) can go wrong. None of
 * them ends the session and none of them moves a label off its fallback:
 * 13 N.3 and 18 AN.15 pin that, 20 N.4 pins the same for the host entry of the
 * Nodes group. Kept here so both suites walk the same list.
 */
export const HOST_FAILURES: Array<
  [string, () => Response | Promise<Response>]
> = [
  [
    '401 session-required',
    () => reply(401, { key: 'session-required', args: [] }),
  ],
  [
    '403 session-not-administrator',
    () => reply(403, { key: 'session-not-administrator', args: [] }),
  ],
  ['500', () => reply(500, 'a manager detail')],
  [
    '503 client-unavailable',
    () => reply(503, { key: 'client-unavailable', args: [] }),
  ],
  ['a network failure', () => Promise.reject(new TypeError('failed to fetch'))],
  ['a body that is not json', () => reply(200, 'not json')],
  ['a body that is not an object', () => reply(200, [])],
  ['the reply of 13 N.10, with no name', () => reply(200, VERSION)],
  ['a name that is not a string', () => reply(200, { ...VERSION, name: 7 })],
  ['a name that is empty', () => reply(200, { ...VERSION, name: '' })],
]

/**
 * One GPU as GET /api/node/devices lists it (fe/briefs/14-gpu-distribution.md
 * section 0): the engine's id, its product name, the backend that probed it and
 * its memory in MiB at the probe. A real answer can leave any of them out or
 * spell it badly: the page reads them forgivingly (GD1.7).
 */
export type Device = {
  id?: string | null
  name?: string | number | null
  backend?: string
  totalMib?: number | string | null
  freeMib?: number | string | null
}

/** What GET /api/node/devices answers: the probe's time (RFC 3339 UTC, `null`
 * when no probe answered), and the devices in the engine's probe order. */
export type DeviceProbe = { probedAt?: string | null; devices?: Device[] }

/** The brief's reply of section 0: two discrete cards and an integrated GPU, in
 * probe order, the CPU left out. */
export const DEVICES: DeviceProbe = {
  probedAt: '2026-11-20T09:14:03Z',
  devices: [
    {
      id: 'CUDA0',
      name: 'NVIDIA GeForce RTX 5080',
      backend: 'CUDA',
      totalMib: 16304,
      freeMib: 15200,
    },
    {
      id: 'ROCm0',
      name: 'AMD Radeon AI PRO R9700',
      backend: 'ROCm',
      totalMib: 32624,
      freeMib: 32420,
    },
    {
      id: 'Vulkan0',
      name: 'Intel Arc Graphics',
      backend: 'Vulkan',
      totalMib: 8129,
      freeMib: 7900,
    },
  ],
}

/** The `model` path of `modelProfileDoc()`'s default section. */
export const MODEL_FILE =
  '/var/lib/private-ai/.llama.cpp/models/Qwen3-27B-Q8_0.gguf'

/**
 * The `<arch>.block_count` and expert counts of one model file, as
 * GET /api/profiles/model/{id}/model-info answers them (fe/briefs/19-layer-sliders.md
 * section 0): `blockCount` every block of the GGUF (the nextn/MTP ones included),
 * `expertCount` and `expertUsed` 0 when the header has none. A real answer can
 * leave a key out or spell it badly, as the device probe's can (GD1.7).
 */
export type ModelFile = {
  blockCount?: number | string | null
  moe?: boolean | null
  expertCount?: number | null
  expertUsed?: number | null
  /** 21 T.14 (brief 21, TP3): the model's tensors, `{name, bytes}` rows, cut by
   *  the manager at 20 000 rows. `unknown` so a test can name a shape of its
   *  own: absent, a string, a row with no `bytes`, a negative `bytes`. */
  tensors?: unknown
  /** 21 T.14: true when the manager cut the list; absent reads as false. */
  tensorsTruncated?: unknown
  /** Brief 100 (100.1): the file's embedded MTP heads, `<arch>.nextn_predict_layers`;
   *  `unknown` so a test can name a shape of its own. */
  mtpHeads?: unknown
}

/**
 * One GET /api/profiles/model/{id}/model-info answer (brief 19 section 0): the
 * `model` the manager read (null when the section names none), the file's facts
 * (null exactly when `reason` is set), and the reason there are none, as a
 * strings key and its arguments: `model-info-fetched` `[key]`,
 * `model-profile-no-model` `[id]`, `model-info-missing` `[path]`,
 * `model-info-unreadable` `[path]`.
 */
export type ModelInfo = {
  model?: string | null
  info?: ModelFile | null
  reason?: { key?: string; args?: (string | number)[] } | null
}

/**
 * What the route answers for a test that says nothing about the model file: no
 * layer counts, the file missing. The page then shows
 * `model-profile-model-facts-none` and keeps brief 14's weight fields
 * (brief 19 decision 2: blocks need a positive block count), so every GD1 and
 * GD2 test is as it was.
 */
export const MODEL_INFO: ModelInfo = {
  model: MODEL_FILE,
  info: null,
  reason: { key: 'model-info-missing', args: [MODEL_FILE] },
}

/**
 * One model profile as GET /api/profiles/model lists it (fe/briefs/api-contract.md,
 * as slice IP5 amends it, IP5.0): `usedBy` are the instance profiles that list
 * the model, in their file order (ARCHITECTURE.md, IP4), and `removable` is
 * `usedBy` empty.
 *
 * `enabled` is the pre-IP5 field: every test that pins the row switch sends it,
 * and the list page still reads it, so it stays until IP5 lands. A row of the
 * IP5 shape carries `usedBy` and no `enabled`: the IP5 tests build those.
 */
export type ModelProfile = {
  id: string
  /** The display name (28 section 0); the id when unnamed, null when unread. */
  name?: string | null
  engine: string
  engineAvailable: boolean
  enabled?: boolean
  /** The instance profiles that list this model, in their file order (IP5.0). */
  usedBy?: string[]
  /** The section's `model` value as the file holds it; "" when unset (2b). */
  model: string
  /** The model profile's tags (31, MT2); absent reads as none. */
  tags?: string[]
  /** One entry per form, llama.cpp first (NB7, brief 121 MP121.1). A row that
   *  leaves it out is given `[{id: engine, available: engineAvailable}]` by the
   *  list route, as the deployed bff sends both until NB8c. */
  engines?: Array<{ id: string; available: boolean }>
}

/**
 * The default model profile list: one profile an instance profile lists and one
 * that none lists, one engine, both switched on (the switch is the pre-IP5
 * shape). The used one is the row whose − cannot act under IP5.
 */
export const MODEL_PROFILES: ModelProfile[] = [
  {
    id: 'Qwen3.6-35B-A3B-UD-Q4_K_XL',
    name: 'Qwen3.6-35B-A3B-UD-Q4_K_XL',
    engine: 'llama.cpp',
    engineAvailable: true,
    engines: [{ id: 'llama.cpp', available: true }],
    enabled: false,
    usedBy: [],
    model:
      '/var/lib/private-ai/.llama.cpp/models/Qwen3.6-35B-A3B-UD-Q4_K_XL.gguf',
  },
  {
    id: 'gemma-3-12b-it',
    name: 'gemma-3-12b-it',
    engine: 'llama.cpp',
    engineAvailable: true,
    engines: [{ id: 'llama.cpp', available: true }],
    enabled: false,
    usedBy: [],
    model: '',
  },
]

/**
 * One server profile as GET /api/profiles/server lists it
 * (fe/briefs/api-contract.md, the proposed section). Only `id` and `tags` are
 * named: the tags are all the tag suggestion reads (brief 15 C2).
 */
/** One row of GET /api/engines (brief 98.B1; the display name is the fe's). */
export type EngineRow = {
  id: string
  name: string
  version: string
  backends: Array<{ name: string; version: string }>
}

export const ENGINE_LLAMA: EngineRow = {
  id: 'llama.cpp',
  name: 'llama.cpp',
  version: '2.99.0',
  backends: [{ name: 'vulkan', version: '1.4' }],
}

export const ENGINE_STRATA: EngineRow = {
  id: 'strata',
  // The API's name is not what the page shows (the strings file is): a different value.
  name: 'strata',
  version: '0.9.0',
  backends: [{ name: 'hip', version: '6.4' }],
}

/** A node with llama.cpp alone: no Strata, no choice drawn (brief 98.11). */
export const ENGINES_ONE: EngineRow[] = [ENGINE_LLAMA]

/** A node with both engines (brief 98.1). */
export const ENGINES_TWO: EngineRow[] = [ENGINE_LLAMA, ENGINE_STRATA]

export type ServerProfile = {
  id: string
  /** False when the engine is no longer installed (brief 98.10). */
  engineAvailable?: boolean
  /** The display name (28 section 0); the id when unnamed, null when unread. */
  name?: string | null
  tags: string[]
  engine?: string
  port?: number
  instance?: string | null
  /** The instance profiles that name this server profile (brief 26, 26.16), in
   * pool order. The contract does not name the field yet, so a test that wants
   * the Used by cell writes it here and the pool of `instanceProfiles` beside
   * it, and the cell passes reading either. */
  usedBy?: string[]
}

/** The default server profile list: the `default` profile, with no tags. */
export const SERVER_PROFILES: ServerProfile[] = [
  { id: 'default', name: 'default', tags: [] },
]

/**
 * One row of GET /api/profiles/instance (brief 26, section 0): the profile's
 * id, the server profile it runs, the model profiles it serves in file order,
 * and the instances that run it. `models` and `usedBy` are ids; the list page
 * spells the instances' names from GET /api/instances, as the Server profiles
 * list does (brief 22, 22 D4.37).
 */
export type InstanceProfile = {
  id: string
  /** The engine of the row's server profile (brief 98.B3); absent on an older bff. */
  engine?: string
  /** False when the engine is no longer installed (brief 98.10). */
  engineAvailable?: boolean
  /** The name the row carries (brief 28 section 0); the select shows it. */
  name?: string | null
  server: string
  models: string[]
  /** The entries (Shadows) the profile holds (brief 89.1); absent on an older bff. */
  shadowCount?: number
  usedBy: string[]
}

/**
 * The reply of GET /api/profiles/instance/{p} (brief 86a, 86.1): each model row
 * carries its `keys` (the count of the entry's keys) and its `values` (the
 * entry's keys as GET .../models/{m} gives them). `models` is built from
 * `[id, values]` pairs the way the bff builds the rows; a test that needs a row
 * with no `values` builds the reply by hand.
 */
export function instanceProfileReadBody(
  models: Array<{ id: string; values: Record<string, string> }>,
): {
  id: string
  server: string
  models: Array<{ id: string; keys: number; values: Record<string, string> }>
  usedBy: string[]
  revision: string
} {
  return {
    id: 'default',
    server: 'default',
    models: models.map((m) => ({
      id: m.id,
      keys: Object.keys(m.values).length,
      values: m.values,
    })),
    usedBy: ['default'],
    revision: 'r1',
  }
}

/**
 * One row of GET /api/instances/{id}/profiles/model (fe/briefs/api-contract.md
 * 868, brief 16 slice 17e): the pool row's fields, plus `enabled` (the 17e
 * record's own value: ARCHITECTURE.md IP4 removes these routes and this field
 * with them, and brief 26 (IP6) rewrites the picker on the instance profile),
 * `value` (the explicit key only, `none` when only `*` covers it), `viaAll`
 * (the row is served through `*`) and `effective` (served by this instance
 * after its next start).
 */
export type InstanceModelRow = ModelProfile & {
  enabled: boolean
  value: 'none' | 'inherit' | 'on' | 'off'
  viaAll: boolean
  effective: boolean
}

/** What GET /api/instances/{id}/profiles/model answers: `all` the section's
 * `*` as the page shows it, and the rows in the pool's order. */
export type InstanceModels = {
  all: 'inherit' | 'none'
  profiles: InstanceModelRow[]
}

/**
 * What `pai_core::assign` makes a row: `on` is served, `off` is not, `inherit`
 * follows the profile's own switch, and `none` (no key of its own) follows the
 * section's `*` and the switch. The fake's default write reply uses it, so a
 * test that names no reply gets a row that reads as the record would.
 */
export const assignEffective = (
  value: InstanceModelRow['value'],
  enabled: boolean,
  all: InstanceModels['all'],
): boolean =>
  value === 'on'
    ? true
    : value === 'off'
      ? false
      : value === 'inherit'
        ? enabled
        : all === 'inherit' && enabled

/**
 * The default answer of the three association routes: `*` is `inherit`, and
 * three rows, one served through `*` (on in the list, no key of its own), one
 * served by an explicit `on` while off in the list (the override), one refused
 * by an explicit `off`.
 */
export const INSTANCE_MODELS: InstanceModels = {
  all: 'inherit',
  profiles: [
    {
      id: 'Qwen3-27B',
      engine: 'llama.cpp',
      engineAvailable: true,
      enabled: true,
      usedBy: ['default'],
      model: '/m/qwen/Qwen3-27B-Q8_0.gguf',
      value: 'none',
      viaAll: true,
      effective: true,
    },
    {
      id: 'Coder-30B',
      engine: 'llama.cpp',
      engineAvailable: true,
      enabled: false,
      usedBy: ['default'],
      model: '/m/coder/Coder-30B.gguf',
      value: 'on',
      viaAll: false,
      effective: true,
    },
    {
      id: 'Old-Coder',
      engine: 'llama.cpp',
      engineAvailable: true,
      enabled: false,
      usedBy: [],
      model: '',
      value: 'off',
      viaAll: false,
      effective: false,
    },
  ],
}

/**
 * The row the fake's default write reply answers with: `id` of the pool the
 * test served (`INSTANCE_MODELS` when the test named no rows), so the reply's
 * `effective` follows the record the test is playing.
 */
function instanceModelRow(
  pool: InstanceModelRow[],
  id: string,
): InstanceModelRow {
  const found = pool.find((p) => p.id === id)
  return (
    found ?? {
      id,
      engine: 'llama.cpp',
      engineAvailable: true,
      enabled: true,
      usedBy: ['default'],
      model: '',
      value: 'none',
      viaAll: true,
      effective: true,
    }
  )
}

/**
 * One model profile as GET /api/profiles/model/{id} reads it (fe/briefs/api-contract.md,
 * the proposed section, the shape of criterion 81). `values` adds to or
 * replaces the keys of the section; `extra` adds, replaces, and with
 * `undefined` drops top-level members (of `revision`, of `id`, of anything:
 * the tests of 2d.66 need to answer without a key of the shape).
 */
/** The id of the model profile `modelProfileDoc` reads by default. The state
 *  line's switch is named by the h1, whose text is the id (24 A2.1), so a test
 *  that lists the page's tab stops names the switch by this. */
export const MODEL_PROFILE_ID = 'Qwen3-27B'

export function modelProfileDoc(
  values: Record<string, string> = {},
  extra: Record<string, unknown> = {},
) {
  return {
    id: MODEL_PROFILE_ID,
    engine: 'llama.cpp',
    engineAvailable: true,
    // The pre-IP5 shape: the page read still carries `enabled`, and every test
    // that pins the switch, the cards of `PLACEMENT_KEYS` and the old `running`
    // answer reads this. Slice IP5 (fe/briefs/22-model-sources.md, IP5.0)
    // removes them; its own tests drop `enabled` from the document they answer
    // with (`ModelProfilePageIP5.test.tsx`), so the files brief 26 rewrites keep
    // running until then. `usedBy` is IP5's addition: the instance profiles
    // that list the model, in pool order.
    enabled: true,
    usedBy: [] as string[],
    values: {
      model: '/var/lib/private-ai/.llama.cpp/models/Qwen3-27B-Q8_0.gguf',
      'spec-type': 'ngram-mod,draft-mtp',
      'ctx-size': '172032',
      ...values,
    },
    projectUrl: 'https://huggingface.co/org/repo',
    revision: 'r-1731628800-42',
    ...extra,
  }
}

/**
 * One GET /api/profiles/instance/{p}/models/{m} answer (brief 26, 26.9; the
 * wire shape of fe/briefs/api-contract.md "IP4: the instance profile routes"):
 * the instance profile, the server profile it runs, the model profile, the
 * pair's placement keys and the revision the save sends back. `values` carries
 * only keys of `PLACEMENT_KEYS`: a key of `MODEL_PROFILE_STAY_KEYS` is the
 * model profile's, which the entry reads by itself and never edits.
 */
export type InstanceProfileModelEntryDoc = {
  profile: string
  server: string
  model: string
  values: Record<string, string | null>
  revision: string
}

export function instanceProfileModelEntryDoc(
  values: Record<string, string | null> = {},
  extra: Record<string, unknown> = {},
): InstanceProfileModelEntryDoc {
  return {
    profile: 'default',
    server: 'default',
    model: MODEL_PROFILE_ID,
    values: {
      'split-mode': 'layer',
      device: 'CUDA0,ROCm0',
      'n-gpu-layers': '999',
      'n-cpu-moe': null,
      'ctx-size': '8192',
      'cache-type-k': 'f16',
      'cache-type-v': 'f16',
      'mmproj-device': 'CUDA0',
      'device-draft': 'CUDA0',
      'load-on-startup': 'false',
      ...values,
    },
    revision: 'r-1731628800-42',
    ...extra,
  }
}

/**
 * One row of GET /api/node/model-files (fe/briefs/api-contract.md 226-245, as
 * the 22P check reads it): the full `path` the manager's walk spells, the bytes
 * of a split model's first shard and its shard count, and the first subfolder
 * under `dir` (`null` for a file sitting in it).
 */
export type ModelFileRow = {
  path: string
  size: number
  shards: number
  category: string | null
}

/** The models folder `modelFilesBody` answers as `dir`. */
export const MODELS_DIR = '/var/lib/llama.cpp/models'

/**
 * One GET /api/node/model-files answer (brief 22, 22 P.4 to P.6a): `files` the
 * rows, `extra` replacing the top-level members (`truncated`, `error`).
 */
export function modelFilesBody(
  files: ModelFileRow[] = MODEL_FILES,
  extra: Record<string, unknown> = {},
) {
  return {
    source: 'local',
    dir: MODELS_DIR,
    files,
    truncated: false,
    error: null,
    ...extra,
  }
}

/**
 * The model profile keys that MOVE into the instance profile's entry, as the
 * Rust side lists them (`crates/core/src/checks.rs`, `PLACEMENT_KEYS`, mirror
 * of 2026-11-27). Slice IP5 (fe/briefs/22-model-sources.md, IP5.5, IP5.7): the
 * model profile page shows no control for any of them, its save never sends
 * one, and the stub's save route below refuses one.
 */
export const PLACEMENT_KEYS: string[] = [
  'device',
  'split-mode',
  'tensor-split',
  'override-tensor',
  'n-gpu-layers',
  'n-cpu-moe',
  'n-cpu-ffn',
  'moe-cache-mib',
  'moe-cache-cpu-share',
  'op-offload',
  'repack',
  'no-host',
  'lazy-mode',
  'load-mode',
  'fit',
  'fit-ctx',
  'fit-target',
  'device-draft',
  'n-gpu-layers-draft',
  'mmproj-device',
  'mmproj-offload',
  'ctx-size',
  'parallel',
  'kv-unified',
  'kv-unified-per-slot',
  'batch-size',
  'ubatch-size',
  'cache-type-k',
  'cache-type-v',
  'flash-attn',
  'cache-ram',
  'ctx-checkpoints',
  'checkpoint-min-step',
  'spec-draft-n-ubatch',
  'spec-draft-type-k',
  'spec-draft-type-v',
  'load-on-startup',
]

/**
 * The model profile keys that STAY in the model profile (`MODEL_PROFILE_STAY_KEYS`
 * on the Rust side, same mirror): the keys slice IP5's page keeps a control for.
 */
export const MODEL_PROFILE_STAY_KEYS: string[] = [
  'model',
  'hf-repo',
  'hf-file',
  'mmproj',
  'model-draft',
  // 38 K.1: the draft's Hugging Face source joins the keys the page keeps.
  'hf-repo-draft',
  'temp',
  'top-k',
  'top-p',
  'min-p',
  'repeat-penalty',
  'presence-penalty',
  'backend-sampling',
  'n-predict',
  'jinja',
  'chat-template-kwargs',
  'prefill-assistant',
  'reasoning',
  'reasoning-format',
  'reasoning-effort',
  'reasoning-preserve',
  'reasoning-budget',
  'reasoning-budget-message',
  'embeddings',
  'pooling',
  'cache-reuse',
  'image-min-tokens',
  'image-max-tokens',
  'spec-type',
  'spec-draft-n-max',
  'spec-draft-n-min',
  'spec-draft-p-min',
  'spec-ngram-mod-n-match',
  'spec-ngram-mod-n-min',
  'spec-ngram-mod-n-max',
  'spec-ngram-simple-size-n',
  'spec-ngram-simple-size-m',
  'spec-ngram-map-k-size-n',
  'spec-ngram-map-k-size-m',
  'spec-ngram-map-k4v-size-n',
  'spec-ngram-map-k4v-size-m',
  'spec-ngram-map-k4v-min-hits',
]

/** A row of `dir`. `category` defaults to the first subfolder, `null` for a
 *  file sitting in `dir` (fe/briefs/api-contract.md 239). */
function modelFile(
  rel: string,
  size: number,
  shards = 1,
  category: string | null = rel.includes('/') ? rel.split('/')[0]! : null,
): ModelFileRow {
  return {
    path: `${MODELS_DIR}/${rel}`,
    size,
    shards,
    category,
  }
}

/**
 * The folder the picker reads when a test says nothing (brief 22, 22 P.5a):
 * main models, a split model listed once as its first shard, a file sitting in
 * `dir`, one under two folders, and one file of each kind P.5a leaves out (a
 * projector, an imatrix, a MTP, an eagle3, a dflash and a dspark draft).
 */
export const MODEL_FILES: ModelFileRow[] = [
  modelFile('qwen/Qwen3-27B-Q8_0.gguf', 17_400_000_000),
  modelFile('qwen/qwen2.5-coder-7b-q5_k_m.gguf', 5_300_000_000),
  modelFile('gemma/gemma-3-12b-it-Q4_K_M.gguf', 8_000_000_000),
  modelFile('deepseek/DeepSeek-R1-Q4_K_M.gguf', 5_000_000_000, 4),
  modelFile('tiny/tiny-openai-f16.gguf', 52_943_360),
  modelFile('models/plain-model.gguf', 3_000_000_000),
  modelFile('Qwen3-27B-Q8_0-mmproj-BF16.gguf', 700_000_000, 1, null),
  modelFile('qwen/Qwen3-27B-IQ4_XS-imatrix.gguf', 17_000_000_000),
  modelFile('qwen/Qwen3-27B-mtp-draft.gguf', 1_200_000_000),
  modelFile('swift/Swift-Flash-Next-eagle3-f16.gguf', 900_000_000),
  modelFile('swift/Swift-Flash-Next-dflash-f16.gguf', 900_000_000),
  modelFile('swift/Swift-Flash-Next-dspark-f16.gguf', 900_000_000),
]

/**
 * One row of GET /api/hf/files (fe/briefs/api-contract.md 736-741): the quant's
 * `tag`, the first shard's `file` and `sha256`, the total `size` and the shard
 * `shards`, the vision projector the repo carries beside it, the `value` a save
 * sends (`hf-repo` is `<repo>:<tag>`, `hf-file` only when several candidates
 * share the tag), and `default` for the row the picker opens on.
 */
export type HfFileRow = {
  tag: string
  file: string
  shards: number
  size: number
  sha256: string
  sidecars: {
    mmproj: string | null
    drafter: { kind: string; file: string } | null
  }
  value: { 'hf-repo': string; 'hf-file'?: string }
  default: boolean
}

/** The repo the fixture spells (the hint's own example). */
export const HF_REPO = 'ggml-org/gemma-3-1b-it-GGUF'

/**
 * The read's `origin` of a profile downloaded from HF_REPO (brief 48, CM6 and
 * CM7d; `api-contract.md` "GET /api/profiles/model/{id}"): the repo, the tag
 * and the 40-character commit. A test passes it as `modelProfileDoc`'s extra.
 */
export const MODEL_ORIGIN = {
  repo: HF_REPO,
  tag: 'Q8_0',
  commit: 'a1b2c3d4e5f60718293a4b5c6d7e8f9012345678',
}

/** The first shard's oid the fixture carries on every row. */
const HF_OID = 'a'.repeat(40)

/**
 * One quant of `HF_REPO`. `extra` replaces members: the row that is
 * `default`, the one with an `mmproj` sidecar, the split one, the one whose
 * tag is shared so its `value` names a `hf-file`.
 */
function hfFile(
  tag: string,
  size: number,
  shards = 1,
  extra: Partial<HfFileRow> = {},
): HfFileRow {
  return {
    tag,
    file: `gemma-3-1b-it-${tag}.gguf`,
    shards,
    size,
    sha256: HF_OID,
    sidecars: { mmproj: null, drafter: null },
    value: { 'hf-repo': `${HF_REPO}:${tag}` },
    default: false,
    ...extra,
  }
}

/**
 * The listing one press of Show quants reads (brief 22, 22 P.9): a row under
 * 0.1 GiB (the ` MiB` spelling), a plain quant, the row that is llama.cpp's
 * default and carries a vision projector, a wide quant, a model split in four
 * parts, and one whose tag is shared by two files, so its `value` names the
 * first shard.
 */
export const HF_FILES: HfFileRow[] = [
  hfFile('Q2_K', 52_943_360),
  hfFile('Q4_K_S', 2_200_000_000),
  hfFile('Q4_K_M', 2_400_000_000, 1, {
    sidecars: { mmproj: 'mmproj-F16.gguf', drafter: null },
    default: true,
  }),
  hfFile('Q8_0', 4_100_000_000),
  hfFile('F16', 5_300_000_000, 4),
  hfFile('BF16', 5_300_000_000, 1, {
    file: 'gemma-3-1b-it-BF16-00001-of-00002.gguf',
    value: {
      'hf-repo': `${HF_REPO}:BF16`,
      'hf-file': 'gemma-3-1b-it-BF16-00001-of-00002.gguf',
    },
  }),
]

/** One `projectors` entry of GET /api/hf/files (brief 40, 40 F.3): the file,
 * its size, its first shard's sha256 and the resolve URL the save takes back. */
export type HfProjectorRow = {
  file: string
  size: number
  sha256: string
  url: string
}

/** One `drafters` entry of GET /api/hf/files (brief 40, 40 F.9): the drafter's
 * first shard, its kind, the `draft-<kind>` spec type, shards, size and sha256. */
export type HfDrafterRow = {
  file: string
  kind: string
  specType: string
  shards: number
  size: number
  sha256: string
}

const hfResolve = (file: string) =>
  `https://huggingface.co/${HF_REPO}/resolve/main/${file}`

/**
 * The projectors of `HF_REPO` (brief 40, 40 F.3): two unsplit `mmproj` files,
 * sorted by path. `mmproj-F16.gguf` is the one `HF_FILES`' default row pairs.
 */
export const HF_PROJECTORS: HfProjectorRow[] = [
  {
    file: 'mmproj-BF16.gguf',
    size: 1_100_000_000,
    sha256: HF_OID,
    url: hfResolve('mmproj-BF16.gguf'),
  },
  {
    file: 'mmproj-F16.gguf',
    size: 800_000_000,
    sha256: HF_OID,
    url: hfResolve('mmproj-F16.gguf'),
  },
]

/** The drafters of `HF_REPO` (brief 40, 40 F.9): one MTP first shard. */
export const HF_DRAFTERS: HfDrafterRow[] = [
  {
    file: 'gemma-3-1b-it-mtp-draft.gguf',
    kind: 'mtp',
    specType: 'draft-mtp',
    shards: 1,
    size: 300_000_000,
    sha256: HF_OID,
  },
]

/**
 * One GET /api/hf/files answer (brief 22, 22 P.8 to P.10a; brief 40, 40 F.3:
 * the answer also carries `projectors` and `drafters`): `files` the rows,
 * `extra` replacing the top-level members (a body spelling `repo` or `files`
 * otherwise, or `projectors: []` for a repo with none).
 */
export function hfFilesBody(
  files: HfFileRow[] = HF_FILES,
  extra: Record<string, unknown> = {},
) {
  return {
    source: 'hf',
    repo: HF_REPO,
    revision: HF_OID,
    projectors: HF_PROJECTORS,
    drafters: HF_DRAFTERS,
    files,
    ...extra,
  }
}

/**
 * A server document (GET /api/instances/{id}/server) with every kind of value.
 * `extra` adds or replaces top-level members, such as `withheld`.
 */
export function serverDoc(
  values: Record<string, unknown> = {},
  extra: Record<string, unknown> = {},
) {
  return {
    revision: 'r-1731628800-42',
    values: {
      Port: 8580,
      Hostname: 'localhost,10.0.0.9,192.168.1.20',
      OpencodeBaseUrl: null,
      OpencodeApiKey: 'sk-local-123',
      Threads: null,
      ThreadsBatch: 16,
      ModelsMax: null,
      ModelsMemoryMargin: 1024,
      Webui: true,
      WebuiMcpProxy: false,
      LogVerbosity: 3,
      SaveStateOnShutdown: true,
      StateDir: '/data/llama-state',
      RocblasUseHipblaslt: 'off',
      RocmHostMemoryGtt: null,
      RocprofAttach: null,
      CudaAllreduce: 'nccl',
      CudaDisableGraphs: false,
      AttnRotDisable: null,
      MoeCacheDirectIo: null,
      ...values,
    },
    defaults: {
      Port: 9931,
      ModelsMax: 4,
      ModelsMemoryMargin: 0,
      OpencodeBaseUrl: 'http://127.0.0.1:8580/v1',
      StateDir: '/var/lib/llama.cpp/state',
    },
    limits: {
      Port: [1, 65535],
      ModelsMax: [0, 2147483647],
      ModelsMemoryMargin: [0, 2147483647],
      Threads: [1, 32],
      ThreadsBatch: [1, 32],
    },
    interfaces: [{ value: '192.168.1.20', label: 'enp5s0 (192.168.1.20)' }],
    ...extra,
  }
}

/**
 * One server profile's document as GET /api/profiles/server/{id} reads it
 * (brief 16, 17a.5): the server document of the instance that runs the profile,
 * plus `instance`, the instance that runs it, and `null` when none does.
 */
export function serverProfileDoc(
  values: Record<string, unknown> = {},
  extra: Record<string, unknown> = {},
) {
  // 26.16: the page reads `usedBy`, the instance profiles that name the
  // profile; `instance` is the 17a field the list fixtures still carry, so a
  // test that sets `instance` (null for a free profile) gets the `usedBy` it
  // implies unless it names one itself.
  const instance = 'instance' in extra ? extra.instance : 'default'
  return serverDoc(values, {
    instance,
    usedBy: typeof instance === 'string' ? [instance] : [],
    ...extra,
  })
}

type Answer = Response | ((init?: RequestInit) => Response | Promise<Response>)

/** GET /api/profiles/names: each pool's `{id: name}` (28 V1e). */
export type ProfileNamesBody = {
  server: Record<string, string>
  instance: Record<string, string>
  model: Record<string, string>
}

/** The fields of a pool row the names read: its id, name and references. */
type NamedRow = {
  id: string
  name?: string | null
  usedBy?: string[]
  server?: string
  models?: string[]
}

type PoolKind = 'server' | 'model' | 'instance'

/**
 * Records the rows a pool route answers with (28 V2a): the names read follows
 * them, so a pool given as a function is never called twice (its counters and
 * its sequence of answers stay the test's). The route's own answer is returned
 * unchanged; the record reads a clone of it.
 */
function track(
  answered: Partial<Record<PoolKind, Promise<NamedRow[]>>>,
  kind: PoolKind,
  res: Promise<Response>,
  shape: 'list' | 'rows',
): Promise<Response> {
  answered[kind] = res.then(
    async (r) => {
      try {
        if (!r.ok) return []
        const body: unknown = await r.clone().json()
        const rows =
          shape === 'rows' ? (body as { rows?: unknown } | null)?.rows : body
        return Array.isArray(rows) ? (rows as NamedRow[]) : []
      } catch {
        return []
      }
    },
    () => [],
  )
  return res
}

/**
 * One pool's `{id: name}`: a row's name, its id when none, nothing when null.
 * An id a row references and no row of the pool holds is named as itself, so a
 * test that names no row of a reference still reads name == id (28 V2a).
 */
function nameMap(rows: NamedRow[], refs: string[]): Record<string, string> {
  const map = new Map<string, string | null>()
  for (const r of rows) map.set(r.id, r.name === undefined ? r.id : r.name)
  for (const id of refs) if (!map.has(id)) map.set(id, id)
  return Object.fromEntries(
    [...map].filter((e): e is [string, string] => e[1] !== null),
  )
}

/**
 * The body of GET /api/hf/account a test that says nothing gets (brief 33,
 * section 2 and api-contract.md M5c): the app id unset, no record, no flow.
 */
export const HF_ACCOUNT: Record<string, unknown> = {
  configured: false,
  connected: false,
  account: null,
  scopes: ['gated-repos'],
  expiresAt: null,
  state: 'none',
  flow: null,
}

/**
 * A device flow as POST /api/hf/account answers it (api-contract.md M5d, brief
 * 33 section 2 A5): the code, the address and the seconds left at the answer.
 */
export const HF_FLOW: Record<string, unknown> = {
  state: 'pending',
  userCode: 'ABCD-EFGH',
  verificationUri: 'https://huggingface.co/device',
  expiresIn: 900,
  key: null,
}

/** One setting as GET /api/settings sends it (brief 36 section 2). */
export type SettingRow = {
  value: string | null
  effective: string | null
  reason: { key: string; args: string[] } | null
  /** Brief 125 (MW125.1): the row is a Windows node's. */
  windows?: boolean
  /** Brief 66 (BL5s): the canonical Bind text, null for an unconverted value. */
  bind?: string | null
  /** Brief 66 (BL5s): the port number, null when the value has none. */
  port?: number | null
  /** Brief 66 (BL5s): the earlier literal while the value is unconverted. */
  legacy?: string | null
  /** Brief 66 (BL5s): the save's `expected`, the revision the page read. */
  revision?: string
  /** Brief 66 (BL5s): the addresses the service answers on, as `http://<addr>:<port>/`
   * (crates/core/src/bind.rs `urls`: a trailing slash, no `/v1`). */
  urls?: string[]
}

/** What GET /api/settings answers (brief 36 section 2). */
export type SettingsBody = {
  settings: Record<string, SettingRow>
  gateway: {
    installed: boolean
    enabled: boolean
    state: string
    /** Brief 68 (NK2): `no`, `loopback` or `network`. */
    open?: string
  }
  gatewaySource: string
}

/** Brief 36 section 2's reply: the web UI and the gateway at their file's
 * values, the range and the models folder at their defaults. */
export const SETTINGS: SettingsBody = {
  settings: {
    'web.listen': {
      value: '0.0.0.0:23601',
      effective: '0.0.0.0:23601',
      reason: null,
    },
    'gateway.listen': {
      value: '10.1.2.3:23600',
      effective: '10.1.2.3:23600',
      reason: null,
      bind: 'all',
      port: 23600,
      revision: 'r1',
    },
    gateway: gatewayRow(),
    'node.engine-ports': {
      value: null,
      effective: '23620-23699',
      reason: null,
    },
    'node.models-dir': {
      value: null,
      effective: '/var/lib/private-ai/models',
      reason: null,
    },
  },
  gateway: { installed: true, enabled: false, state: 'inactive' },
  gatewaySource: 'manager',
}

/** One figure of the `gateway` row (GQ5a): the file's line (`value`, absent or
 * null when the line is) and the figure in use. */
export type GatewayFigure = { value?: number | null; effective: number }

/** The keepalive switch of the `gateway` row (77 KA.2): the file's line
 * (`value`, a boolean, null when the file has no line or a line that is no
 * boolean) and the state in use. */
export type GatewaySwitch = { value?: boolean | null; effective: boolean }

/** The `gateway` row of GET /api/settings (brief 68 GQ.2; ARCHITECTURE.md
 * "Waiting for a place"): the five limits, the four keepalive members (77
 * KA.2), the section's `revision` the page's one Save sends, and the first
 * line the bounds refuse. The address stays in the `gateway.listen` row. */
export type GatewayRow = {
  inFlight: GatewayFigure
  queueLength: GatewayFigure
  queueWait: GatewayFigure
  bodySize: GatewayFigure
  affinityTtl: GatewayFigure
  keepalive: GatewaySwitch
  keepaliveIdle: GatewayFigure
  keepaliveInterval: GatewayFigure
  keepaliveCount: GatewayFigure
  switchStay: GatewayFigure
  switchIdle: GatewayFigure
  switchWait: GatewayFigure
  switchHeld: GatewayFigure
  switchCooling: GatewayFigure
  switchClose: GatewayFigure
  switchStop: GatewayFigure
  switchStart: GatewayFigure
  switchRetryAfter: GatewayFigure
  revision: string
  reason: { key: string; args: string[] } | null
}

/** The `gateway` row with every line absent: the defaults in use (77 KA.2:
 * the keepalive on, the idle 30 s, the interval 10 s, the count 3). Typed as a
 * SettingRow so it sits in `SettingsBody.settings`. */
export function gatewayRow(over: Partial<GatewayRow> = {}): SettingRow {
  const row: GatewayRow = {
    inFlight: { effective: 32 },
    queueLength: { effective: 256 },
    queueWait: { effective: 30 },
    bodySize: { effective: 32 },
    affinityTtl: { effective: 3600 },
    keepalive: { value: null, effective: true },
    keepaliveIdle: { effective: 30 },
    keepaliveInterval: { effective: 10 },
    keepaliveCount: { effective: 3 },
    // 133.12: the nine switching figures, no line, the defaults in use.
    switchStay: { value: null, effective: 120 },
    switchIdle: { value: null, effective: 0 },
    switchWait: { value: null, effective: 900 },
    switchHeld: { value: null, effective: 16 },
    switchCooling: { value: null, effective: 600 },
    switchClose: { value: null, effective: 5 },
    switchStop: { value: null, effective: 340 },
    switchStart: { value: null, effective: 670 },
    switchRetryAfter: { value: null, effective: 30 },
    revision: 'g1',
    reason: null,
    ...over,
  }
  return row as unknown as SettingRow
}

/** One interface as GET /api/node/interfaces sends it (brief 66 BL5). */
export type InterfaceRow = {
  name: string
  up: boolean
  loopback: boolean
  addresses: {
    ip: string
    scope: 'loopback' | 'link-local' | 'private' | 'public'
  }[]
}

/** The node's interfaces as the BL5 fixture lists them (brief 66 section 8):
 * eno1 up with a private, a link-local and a public address; wlan0 down with
 * none; lo the loopback one. */
export const INTERFACES: InterfaceRow[] = [
  {
    name: 'lo',
    up: true,
    loopback: true,
    addresses: [
      { ip: '127.0.0.1', scope: 'loopback' },
      { ip: '::1', scope: 'loopback' },
    ],
  },
  {
    name: 'eno1',
    up: true,
    loopback: false,
    addresses: [
      { ip: '192.168.50.210', scope: 'private' },
      { ip: 'fe80::7', scope: 'link-local' },
      { ip: '2001:db8::7', scope: 'public' },
    ],
  },
  { name: 'wlan0', up: false, loopback: false, addresses: [] },
]

/** `SETTINGS` with some settings replaced. */
export function settingsWith(
  over: Record<string, Partial<SettingRow>>,
  extra: Partial<SettingsBody> = {},
): SettingsBody {
  const settings: Record<string, SettingRow> = { ...SETTINGS.settings }
  for (const [id, row] of Object.entries(over))
    settings[id] = { ...settings[id]!, ...row }
  return { ...SETTINGS, ...extra, settings }
}

export type BffOptions = {
  /**
   * GET /api/settings (brief 36 section 2): the body to answer 200 with, or
   * the reply. Where it names none the route rejects as an unknown one does.
   */
  settings?: SettingsBody | Record<string, unknown> | Answer
  /**
   * GET /api/engines (brief 98.B1): the rows to answer 200 with, or the reply.
   * Where it names none the node has llama.cpp alone, as a node without Strata
   * installed answers.
   */
  engines?: EngineRow[] | Answer
  /**
   * PUT /api/settings/{setting} (brief 55 NS4c): the reply to every write, or a
   * function of the request's init (its headers, its body by the call log).
   * Where it names none the route rejects as an unknown one does.
   */
  settingsPut?: Answer
  /**
   * GET /api/node/interfaces (brief 66 BL5): the reply to every read, or a
   * function of the request's init. Where it names none the route answers 200
   * with `INTERFACES`.
   */
  interfaces?: Answer
  /**
   * PUT /api/gateway/enabled (brief 58 GS.3, body `{"enabled": bool}`): the reply
   * to every write, or a function of the request's init. Where it names none
   * the route rejects as an unknown one does.
   */
  gatewayPut?: Answer
  /**
   * GET /api/gateway/enabled (brief 59, GL.1): the reply to every poll read, or
   * a function of the request's init. Where it names none the route answers 200
   * with the arrival unit: the `gateway` of `settings` when that is a body, else
   * the default body's (installed, off, inactive), so a long-running fake keeps
   * working and its page sees no change.
   * The first read of the fake is the nav's (brief 62 GE.1, sent at sign-in,
   * never by a page): it takes `navGateway`, not this option, so the polls a
   * test counts start at its first poll.
   */
  gatewayEnabled?: Answer
  /**
   * GET /api/gateway/enabled, the nav's one read of the session (brief 62
   * GE.1): the reply to the first read of the fake, or a function of its init.
   * Where it names none the first read answers the arrival unit as above.
   */
  navGateway?: Answer
  /**
   * GET /api/gateway/keys (brief 61 GK.2, 61a): the reply to every read, or a
   * function of the request's init. Where it names none the route rejects as an
   * unknown one does, so the card shows its failure.
   */
  gatewayKeys?: Answer
  /**
   * GET /api/gateway/routes (brief 111 GS111a): the reply to every read, or a
   * function of the request's init. Where it names none the route rejects as an
   * unknown one does, so the section shows its read-failed line.
   */
  gatewayRoutes?: Answer
  /**
   * GET /api/gateway/traffic (brief 132 LT4b): the reply to every try, a
   * stream of `fakeStream().respond(init)` or a refusal. Default: a stream
   * with one empty frame, left open.
   */
  gatewayTraffic?: Answer
  /**
   * GET /api/gateway/speeds (brief 136): the reply to every read, or a
   * function of the request's init. Default: 200 with no configuration.
   */
  gatewaySpeeds?: Answer
  /**
   * GET /api/gateway/speeds/configurations (brief 136 SH8b). Default: 200 with
   * no configuration.
   */
  gatewaySpeedsList?: Answer
  /**
   * DELETE /api/gateway/keys/{id} (brief 61 GK.4, 61a): the reply to every
   * delete, or a function of the request's init. Where it names none the route
   * rejects as an unknown one does.
   */
  gatewayKeyDelete?: Answer
  /**
   * POST /api/gateway/keys (brief 61 GK.9, 61b): the reply to every create, or a
   * function of the request's init (its body is the `{name}` sent). Where it
   * names none the route rejects as an unknown one does.
   */
  gatewayKeyCreate?: Answer
  /** GET /api/session: `{"user":"alice"}`, 401 signed out, or the reply. Default signed in. */
  session?: 'signed-in' | 'signed-out' | Answer
  /** POST /api/session: the reply. Default 200 `{"user":"alice"}`. */
  signIn?: Answer
  /** DELETE /api/session: the reply. Default 204. */
  signOut?: Answer
  /**
   * GET /api/version (brief 18 section 0): the body to answer 200 with, or the
   * reply. Default 200 `{"version": "2.99.0", "os": {...}}`: the Overview's
   * version line, and the operating system About shows (AN.3). It carries no
   * `name` on purpose: a default host name would red every test that finds the
   * nav's label at its fallback "Instances" (13 N.4), so a test that wants the
   * host names one (`VERSION_HOST`).
   */
  version?: VersionBody | Record<string, unknown> | Answer
  /**
   * GET /api/node (fe/briefs/13-node-about.md section 0): the node to answer
   * 200 with, or the reply. A test names one (`NODE`, the brief's reply, is
   * exported for it); where it names none the route rejects as an unknown one
   * does, so a test that never reads the host finds the labels at their
   * fallback "Instances" (13 N.4).
   */
  node?: NodeInfo | Record<string, unknown> | Answer
  /**
   * GET /api/node/devices (brief 14 section 0, fe/briefs/api-contract.md): the
   * probe to answer 200 with, or the reply. A test names one (`DEVICES`, the
   * brief's reply, is exported for it). Where it names none the route rejects as
   * an unknown one does, so a page that reads the GPUs sees GD1.7's failure and
   * every other card stays as today (brief 14, section 6, decision 5).
   */
  devices?: DeviceProbe | Record<string, unknown> | Answer
  /**
   * GET /api/node/metrics (brief 70 MT.1, M5): the body to answer 200 with, or
   * the reply. Default `METRICS`: the live sample of MT.27 (three cards, RAM
   * 21000 of 65536 MiB, CPU 250 per mille).
   */
  metrics?: Record<string, unknown> | Answer
  /**
   * GET /api/node/metrics/history?range=<r> (brief 70 MT.15): the body to
   * answer 200 with, or the reply (a function sees the request's init only:
   * the range is on the call log's path). Default `HISTORY`.
   */
  metricsHistory?: Record<string, unknown> | Answer
  /**
   * GET /api/profiles/model/{id}/model-info (brief 19 section 0): the facts body
   * to answer 200 with, or the reply. A test names one (`MODEL_INFO`, no layer
   * counts, is exported for it). Where it names none the route answers
   * `MODEL_INFO`, so a page that says nothing about the model file keeps brief
   * 14's weight fields and its layer fields as they are (brief 19, section 6).
   */
  modelInfo?: ModelInfo | Record<string, unknown> | Answer
  /** GET /api/instances: the instances, or the reply. Default INSTANCES. */
  instances?: Instance[] | Answer
  /** GET /api/profiles/model: the model profiles, or the reply. Default MODEL_PROFILES. */
  modelProfiles?: ModelProfile[] | Answer
  /** Send the `modelProfiles` rows as given, with no `engines` filled in and the
   *  retired fields left as the fixture has them (brief 121, MP121.17). */
  modelProfilesRaw?: boolean
  /**
   * GET /api/node/model-files (brief 22, 22 P.4): the rows to answer 200 with,
   * or the reply. Default MODEL_FILES (the fixture of 22 P.5a), so a form that
   * says nothing reads a folder with main models and the files P.5a leaves out.
   */
  modelFiles?: ModelFileRow[] | Answer
  /**
   * GET /api/hf/files?repo=<id> (brief 22, 22 P.8): the quants to answer 200
   * with, or the reply. Default HF_FILES (the fixture of 22 P.9), so a form
   * that says nothing lists six quants, one of them llama.cpp's default, one
   * split in four parts and one naming a `hf-file`.
   */
  hfFiles?: HfFileRow[] | Answer
  /**
   * POST /api/downloads (brief 48, CM6, api-contract.md): the reply to the n-th
   * start (from 1), given the parsed body. Default 202 {"job": "dl00000001"}.
   */
  downloadStart?: (
    body: unknown,
    n: number,
    init?: RequestInit,
  ) => Response | Promise<Response>
  /**
   * DELETE /api/downloads/{job} (brief 48, CM6, api-contract.md): the reply to a
   * cancel (no query) and to a discard (`?discard=1`). Default 204.
   */
  downloadCancel?: Answer
  downloadDiscard?: Answer
  /**
   * GET /api/downloads (brief 48, CM6): the reply, the jobs in start order.
   * Default 200 {"jobs": []}.
   */
  downloads?: Record<string, unknown> | Answer
  /**
   * GET /api/strata/scan?profile=<id> (brief 99.3, api-contract.md): the reply
   * to the n-th read (from 1) of the profile `profile`, as the test names it.
   * Default: no route answered, so a card that never scans is never answered.
   */
  strataScan?: (profile: string, n: number) => Response | Promise<Response>
  /**
   * POST /api/strata/prepare (brief 99.10, api-contract.md): the reply to the
   * n-th start (from 1), given the parsed body. Default 202 {"job": "pr00000001"}.
   */
  strataPrepare?: (body: unknown, n: number) => Response | Promise<Response>
  /**
   * GET /api/hf/search?q=&sort= (brief 38, 38 H.1): the body of the 200, or
   * the reply. A function counts its own calls for a second answer; the query string is the test's to read off `calls`. Default: no
   * route answered, so a page that never searches never calls it.
   */
  hfSearch?: Record<string, unknown> | Answer
  /**
   * GET /api/hf/account (brief 33 section 2, api-contract.md M5c): the account
   * to answer 200 with, or the reply. Default `HF_ACCOUNT`: no app id, no
   * account, so a page that says nothing shows no Hugging Face state beyond
   * "no account" and no button that needs the app id.
   */
  hfAccount?: Record<string, unknown> | Answer
  /**
   * DELETE /api/hf/account (api-contract.md M5c): the reply. Default 200
   * `{"revoked": true}`.
   */
  hfDisconnect?: Answer
  /**
   * POST /api/hf/account (api-contract.md M5d): the reply. Default 202 with
   * `HF_FLOW`.
   */
  hfConnect?: Answer
  /**
   * DELETE /api/hf/account/flow (api-contract.md M5d): the reply. Default 204.
   */
  hfCancel?: Answer
  /**
   * POST /api/profiles/model (brief 22, 22 C.5): the reply to the n-th create
   * (from 1), given the parsed body. Default 201 `{"id": <the body's id>}`.
   */
  modelProfileCreate?: (
    body: unknown,
    n: number,
    init?: RequestInit,
  ) => Response | Promise<Response>
  /**
   * GET /api/profiles/server (brief 15 C2): the server profiles, or the reply.
   * Default SERVER_PROFILES, the `default` profile with no tags, so a test that
   * says nothing suggests nothing.
   */
  serverProfiles?: ServerProfile[] | Answer
  /**
   * GET /api/profiles/names (28 V1e, V2a): the reply, or the three maps
   * {server, instance, model} as the bff answers them. Default: the names of
   * the pools that are arrays (a row's name, its id when none, nothing for a
   * null row); a pool that is not an array counts as its default rows.
   */
  profileNames?: ProfileNamesBody | Answer
  /**
   * GET /api/profiles/model/{id}: the reply per decoded id. Default 200 modelProfileDoc
   * with the `id` of the request (the file spells it as asked).
   */
  modelProfile?: (
    id: string,
    init?: RequestInit,
  ) => Response | Promise<Response>
  /**
   * GET /api/profiles/model/{id}/document (brief 121, NB8b): the reply to the
   * n-th read of the decoded id (from 1). Absent, the route is derived from
   * `modelProfile` (or the default `modelProfileDoc`) by `documentOf`, so a
   * page test written for the per-engine document reads the same facts.
   */
  modelDocument?: (
    id: string,
    n: number,
    init?: RequestInit,
  ) => Response | Promise<Response>
  /**
   * PUT /api/profiles/model/{id}/document: the reply to the n-th save (from 1),
   * given the real body `{revision, values?, forms?}`. Absent, the save goes to
   * `modelProfileSave` as the per-engine body it stands for (neutral keys in
   * the engine's spelling), a 422 gaining `part` and `saved`; the default is
   * `modelProfileSave`'s, 200 `{"revision": "r2", "running": false}`.
   */
  modelDocumentSave?: (
    body: unknown,
    id: string,
    n: number,
    init?: RequestInit,
  ) => Response | Promise<Response>
  /**
   * PUT /api/profiles/model/{id}: the reply to the n-th save (from 1), given the
   * parsed body and the decoded id. Default 200 {"revision": "r2",
   * "running": []} (fe/briefs/api-contract.md, as IP5.0 amends it: the save
   * answers the running instances whose render lists the model, as ids).
   */
  modelProfileSave?: (
    body: unknown,
    id: string,
    n: number,
    init?: RequestInit,
  ) => Response | Promise<Response>
  /**
   * DELETE /api/profiles/model/{id}/forms/{engine} (brief 121, MP121.15): the
   * reply to the n-th delete (from 1) of that path. Default 200 with empty
   * `running` and `notConverged`.
   */
  modelFormDelete?: (
    id: string,
    engine: string,
    n: number,
    init?: RequestInit,
  ) => Response | Promise<Response>
  /**
   * DELETE /api/profiles/model/{id} (brief 22, 22 D.3): the reply to the n-th
   * delete (from 1) of the decoded id. Default 204.
   */
  modelProfileDelete?: (
    id: string,
    n: number,
    init?: RequestInit,
  ) => Response | Promise<Response>
  /**
   * GET /api/profiles/model/{id}/files (brief 48, CM7c): the reply, or the
   * body of the 200. Default `{files: []}`, a profile that links no file. A
   * function answer may count its own calls; a rejected promise is a network
   * failure.
   */
  modelProfileFiles?: Answer
  /**
   * DELETE /api/profiles/model/{id}?files=<roles> (brief 48, CM7c): the reply
   * to the n-th such delete (from 1) of the decoded id, with the decoded query
   * (`model,mmproj,draft` as the page sends it). Default 200 with nothing
   * removed.
   */
  modelProfileDeleteWithFiles?: (
    id: string,
    files: string,
    n: number,
    init?: RequestInit,
  ) => Response | Promise<Response>
  /**
   * PUT /api/profiles/model/{id}/tags (brief 31, A.5): the reply to the n-th
   * write of the decoded id's tags (from 1), given the parsed body. Default 204.
   */
  modelProfileTags?: (
    body: unknown,
    id: string,
    n: number,
    init?: RequestInit,
  ) => Response | Promise<Response>
  /** GET /api/instances/{id}/server: the reply per id. Default serverDoc(). */
  server?: (id: string, init?: RequestInit) => Response | Promise<Response>
  /**
   * PUT /api/instances/{id}/server: the reply to the n-th save (from 1), given
   * the parsed body. Default 200 {"revision": "r-2", "running": false}.
   */
  save?: (
    body: unknown,
    n: number,
    init?: RequestInit,
  ) => Response | Promise<Response>
  /**
   * GET /api/profiles/server/{id} (brief 16, 17a.6): the reply per decoded id.
   * Default 200 `serverProfileDoc()`, the server document with
   * `"instance": "default"`.
   */
  serverProfile?: (
    id: string,
    init?: RequestInit,
  ) => Response | Promise<Response>
  /**
   * PUT /api/profiles/server/{id} (brief 16, 17a.7): the reply to the n-th save
   * of the profile the page shows (from 1), given the parsed body. The shape of
   * `save`, whose replies these tests reuse: the id is the one the test opened.
   * Default 200 {"revision": "r-2", "running": false}.
   */
  serverProfileSave?: (
    body: unknown,
    n: number,
    init?: RequestInit,
  ) => Response | Promise<Response>
  /**
   * POST /api/profiles/server (brief 16, 17b.4): the reply to the n-th create
   * (from 1), given the parsed body `{"engine","id","port"}`.
   * Default 201 `{"id": <the body's id>}`, the reply the page goes to.
   */
  serverProfileCreate?: (
    body: unknown,
    n: number,
    init?: RequestInit,
  ) => Response | Promise<Response>
  /**
   * DELETE /api/profiles/server/{id} (brief 16, 17b.8): the reply to the n-th
   * delete (from 1) of the decoded id. Default 204.
   */
  serverProfileDelete?: (
    id: string,
    n: number,
    init?: RequestInit,
  ) => Response | Promise<Response>
  /**
   * POST /api/instances/{id}/start, /stop or /restart: the reply to the n-th
   * run action (from 1, all three counted together). Default 204.
   */
  run?: (
    action: 'start' | 'stop' | 'restart',
    id: string,
    n: number,
    init?: RequestInit,
  ) => Response | Promise<Response>
  /**
   * GET and PUT /api/instances/{id}/boot. `read`: the reply to the n-th GET
   * (from 1), default 200 {"enabled": false}. `write`: the reply to the n-th
   * PUT (from 1), given the parsed body, default 200 with the body's
   * `enabled` echoed.
   */
  /** PUT /api/instances/{id}/start-on-request (brief 127): the reply to the
   * n-th PUT (from 1), default 200 with the body's `enabled` echoed. */
  startOnRequest?: (
    body: unknown,
    id: string,
    n: number,
  ) => Response | Promise<Response>
  /** PUT /api/instances/{id}/turns (brief 127): the reply to the n-th PUT
   * (from 1), default 204. */
  turns?: (body: unknown, id: string, n: number) => Response | Promise<Response>
  boot?: {
    read?: (
      id: string,
      n: number,
      init?: RequestInit,
    ) => Response | Promise<Response>
    write?: (
      body: unknown,
      id: string,
      n: number,
      init?: RequestInit,
    ) => Response | Promise<Response>
  }
  /**
   * PUT /api/instances/{id}/tags: the reply to the n-th save of the instance's
   * own tags (from 1), given the parsed body and the decoded id. Brief 12
   * (fe/briefs/api-contract.md): the body is `{"tags": [...]}`, the answer
   * 204. Default 204.
   */
  instanceTags?: (
    body: unknown,
    id: string,
    n: number,
    init?: RequestInit,
  ) => Response | Promise<Response>
  /**
   * PUT /api/profiles/{server,instance,model}/{id}/name (28 V1b, V2d): the reply
   * to the n-th rename of the profile (from 1), given the kind, the parsed body
   * `{"name"}` and the decoded id. Default 204 for a server or instance
   * profile, 200 `{"running": [], "notConverged": []}` for a model profile.
   */
  profileRename?: (
    kind: 'server' | 'instance' | 'model',
    body: unknown,
    id: string,
    n: number,
    init?: RequestInit,
  ) => Response | Promise<Response>
  /**
   * PUT /api/instances/{id}/label: the reply to the n-th save of the instance's
   * label (from 1), given the parsed body and the decoded id. Brief 16, 16
   * 17f.6: the body is `{"label": <the text trimmed>}`, the answer 204 with no
   * body. Default 204.
   */
  instanceLabel?: (
    body: unknown,
    id: string,
    n: number,
    init?: RequestInit,
  ) => Response | Promise<Response>
  /**
   * GET /api/profiles/instance (brief 26, section 0): the rows to answer 200
   * with, as `{rows: [{id, server, models, usedBy}]}` in file order, or the
   * reply. Where a test names none the route rejects as an unknown one does,
   * so a page that never lists instance profiles sees nothing.
   */
  instanceProfiles?: InstanceProfile[] | Answer
  /**
   * POST /api/profiles/instance (brief 26, 26.4): the reply to the n-th create
   * (from 1), given the parsed body `{"id","server"}`. Default 201
   * `{"id": <the body's id>}`.
   */
  instanceProfileCreate?: (
    body: unknown,
    n: number,
    init?: RequestInit,
  ) => Response | Promise<Response>
  /**
   * DELETE /api/profiles/instance/{id} (brief 26, 26.3): the reply to the n-th
   * delete (from 1) of the decoded id. Default 204.
   */
  instanceProfileDelete?: (
    id: string,
    n: number,
    init?: RequestInit,
  ) => Response | Promise<Response>
  /**
   * GET /api/profiles/instance/{p} (brief 26, section 0): the reply, per read.
   * Where a test names none, the route answers 404 `no-instance-profile-named`,
   * the manager's refusal of an id the pool has not got: the list page never
   * reads it, and the page's own tests name their answers.
   */
  instanceProfile?:
    Answer | ((init?: RequestInit) => Response | Promise<Response>)
  /**
   * PUT /api/profiles/instance/{p}/server (brief 26, 26.6;
   * fe/briefs/api-contract.md IP4): the reply to the n-th switch (from 1),
   * given the parsed body `{"server"}`. Default 200 with the affected answer,
   * nothing running: `{"running": [], "notConverged": []}`.
   */
  instanceProfileServerSet?: (
    body: unknown,
    n: number,
    init?: RequestInit,
  ) => Response | Promise<Response>
  /**
   * POST /api/profiles/instance/{p}/models (brief 26, 26.8; IP4): the reply to
   * the n-th add (from 1), given the parsed body `{"model"}`. Default 201 with
   * the affected answer, nothing running.
   */
  instanceProfileModelAdd?: (
    body: unknown,
    n: number,
    init?: RequestInit,
  ) => Response | Promise<Response>
  /**
   * DELETE /api/profiles/instance/{p}/models/{m} (brief 26, 26.8; IP4): the
   * reply to the n-th remove (from 1) of the decoded profile and model. Default
   * 200 with the affected answer, nothing running.
   */
  instanceProfileModelRemove?: (
    profile: string,
    model: string,
    n: number,
    init?: RequestInit,
  ) => Response | Promise<Response>
  /**
   * GET /api/profiles/instance/{p}/models/{m} (brief 26, 26.9; IP4): the reply
   * to the n-th read (from 1) of the decoded profile and model. Default 200
   * with `instanceProfileModelEntryDoc()`.
   */
  instanceProfileModelEntry?: (
    profile: string,
    model: string,
    n: number,
    init?: RequestInit,
  ) => Response | Promise<Response>
  /**
   * PUT /api/profiles/instance/{p}/models/{m} (brief 26, 26.11; IP4): the reply
   * to the n-th save (from 1) of the decoded profile and model, given the
   * parsed body `{"values","revision"}`. Default 200 with a new revision and
   * nothing running.
   */
  instanceProfileModelSave?: (
    body: unknown,
    profile: string,
    model: string,
    n: number,
    init?: RequestInit,
  ) => Response | Promise<Response>
  /**
   * PUT /api/profiles/instance/{p}/models/{m}/enabled (brief 96 section 5; the
   * route of STEP 35c): the reply to the n-th switch of the entry (from 1),
   * given the parsed body `{"enabled"}`. Default 200 with the affected answer,
   * nothing running.
   */
  instanceProfileEntryEnabled?: (
    body: unknown,
    profile: string,
    entry: string,
    n: number,
    init?: RequestInit,
  ) => Response | Promise<Response>
  /**
   * POST /api/instances (brief 16, 16 17c.4): the reply to the n-th create
   * (from 1), given the parsed body `{"engine","id","serverProfile"}`.
   * Default 201 `{"id": <the body's id>}`, the reply the app lands on.
   */
  instanceCreate?: (
    body: unknown,
    n: number,
    init?: RequestInit,
  ) => Response | Promise<Response>
  /**
   * DELETE /api/instances/{id} (brief 16, 16 17c.7): the reply to the n-th
   * delete (from 1) of the decoded id. Default 204.
   */
  instanceDelete?: (
    id: string,
    n: number,
    init?: RequestInit,
  ) => Response | Promise<Response>
  /**
   * PUT /api/instances/{id}/profiles/server (brief 16, 16 17d.7): the reply to
   * the n-th switch (from 1), given the parsed body `{"serverProfile": <id>}`
   * and the decoded instance id. Default 200 `{"running": false}`
   * (fe/briefs/api-contract.md).
   */
  instanceServerProfile?: (
    body: unknown,
    id: string,
    n: number,
    init?: RequestInit,
  ) => Response | Promise<Response>
  /**
   * GET /api/instances/{id}/profiles/model (brief 16, 17e.1): the document to
   * answer 200 with, or the reply. Default `INSTANCE_MODELS`.
   */
  instanceModels?: InstanceModels | Record<string, unknown> | Answer
  /**
   * PUT /api/instances/{id}/profiles/model (brief 16, 17e.3): the reply to the
   * n-th write of `*` (from 1), given the parsed body `{"all"}` and the decoded
   * instance id. Default 200 `{"running": false}`.
   */
  instanceModelsAll?: (
    body: unknown,
    id: string,
    n: number,
    init?: RequestInit,
  ) => Response | Promise<Response>
  /**
   * PUT /api/instances/{id}/profiles/model/{profile} (brief 16, 17e.6): the
   * reply to the n-th row write (from 1), given the parsed body `{"value"}`, the
   * decoded instance id, the decoded profile id and n. Default 200 with
   * `effective` the row the word leaves (the rule of `pai_core::assign`) and
   * `running: false`.
   */
  instanceModelsProfile?: (
    body: unknown,
    id: string,
    profile: string,
    n: number,
    init?: RequestInit,
  ) => Response | Promise<Response>
  /**
   * PUT /api/instances/{id}/profile (brief 26, 26.13): the reply to the n-th
   * switch (from 1), given the parsed body `{"instanceProfile": <id>}` and the
   * decoded instance id. Default 200 with the affected answer and nothing
   * running, `{"running": [], "notConverged": []}`
   * (fe/briefs/api-contract.md IP4d).
   */
  instanceProfileSwitch?: (
    body: unknown,
    id: string,
    n: number,
    init?: RequestInit,
  ) => Response | Promise<Response>
  /**
   * PUT /api/instances/{id}/address (brief 26, 26.14): the reply to the n-th
   * save (from 1), given the parsed body `{"hostname", "port"}` and the decoded
   * instance id. Default 200 with the affected answer and nothing running.
   */
  instanceAddress?: (
    body: unknown,
    id: string,
    n: number,
    init?: RequestInit,
  ) => Response | Promise<Response>
}

/** A request the fake saw. A call to a model profile's `/document` route is
 *  logged under the per-engine path and body (`via: 'document'`), so the many
 *  page tests that pin `PUT /api/profiles/model/<id>` keep pinning the same
 *  facts; `fakeBff().documents` holds the real requests (brief 121, NB8b). */
export type Call = {
  method: string
  path: string
  body: unknown
  via?: 'document'
}

function answer(a: Answer, init?: RequestInit): Promise<Response> {
  return Promise.resolve(typeof a === 'function' ? a(init) : a)
}

/**
 * A single profile's read answers its id as `name` when its body names none:
 * the bff always sends one (28 V2b), so a fixture body that leaves it out reads
 * as the profile named by its id. A refusal and a body that is no object pass.
 */
const NEUTRAL_KEYS = [
  'temperature',
  'top-k',
  'top-p',
  'min-p',
  'presence-penalty',
  'repetition-penalty',
  'reasoning-effort',
]
const NEUTRAL_OF_LLAMA: Record<string, string> = {
  temp: 'temperature',
  'repeat-penalty': 'repetition-penalty',
}
const LLAMA_OF_NEUTRAL: Record<string, string> = {
  temperature: 'temp',
  'repetition-penalty': 'repeat-penalty',
}

function isObj(v: unknown): v is Record<string, unknown> {
  return typeof v === 'object' && v !== null && !Array.isArray(v)
}

/**
 * The document GET /api/profiles/model/{id}/document answers (brief 121,
 * api-contract.md "NB7"), derived from a per-engine document (what
 * `modelProfileDoc()` builds, or a strata one): the seven neutral keys move to
 * `values` in the neutral spelling, the rest is the one form's `values`.
 */
export function documentOf(old: Record<string, unknown>) {
  const strata = old.engine === 'strata'
  const values: Record<string, string> = {}
  const form: Record<string, string> = {}
  for (const [k, v] of Object.entries(
    isObj(old.values) ? (old.values as Record<string, string>) : {},
  )) {
    const nk = NEUTRAL_OF_LLAMA[k] ?? k
    if (NEUTRAL_KEYS.includes(nk)) values[nk] = v
    else if (k !== 'display-name') form[k] = v
  }
  const available = old.engineAvailable !== false
  const shadows = Array.isArray(old.shadows)
    ? old.shadows.map((s) =>
        isObj(s) ? { engine: strata ? 'strata' : 'llama.cpp', ...s } : s,
      )
    : undefined
  return {
    id: old.id,
    ...('name' in old ? { name: old.name } : {}),
    values,
    ...('tags' in old ? { tags: old.tags } : {}),
    revision: old.revision,
    ...(old.usedBy !== undefined ? { usedBy: old.usedBy } : {}),
    ...(shadows !== undefined ? { shadows } : {}),
    forms: {
      'llama.cpp': strata
        ? null
        : {
            available,
            values: form,
            projectUrl: old.projectUrl ?? '',
            origin: old.origin ?? null,
          },
      strata: strata ? { available, values: form } : null,
    },
  }
}

/** The per-engine save body a document save stands for: the neutral keys in
 *  the engine's spelling beside the form's keys. */
function oldSaveBody(body: unknown, engine: string): unknown {
  if (!isObj(body)) return body
  const out: Record<string, unknown> = {}
  for (const [k, v] of Object.entries(isObj(body.values) ? body.values : {}))
    out[engine === 'strata' ? k : (LLAMA_OF_NEUTRAL[k] ?? k)] = v
  if (isObj(body.forms))
    for (const form of Object.values(body.forms))
      if (isObj(form)) Object.assign(out, form)
  return { revision: body.revision, values: out }
}

/** A per-engine document's reply as the document route answers it. */
async function documentReply(
  res: Promise<Response> | Response,
): Promise<Response> {
  const r = await res
  if (!r.ok) return r
  let body: unknown
  try {
    body = await r.clone().json()
  } catch {
    return r
  }
  if (!isObj(body) || !isObj(body.values)) return r
  return reply(r.status, documentOf(body))
}

/** A per-engine 422 as the document save answers it: `part` and `saved` added,
 *  an engine spelling of a neutral key renamed. */
async function documentRefusal(
  res: Promise<Response> | Response,
  engine: string,
): Promise<Response> {
  const r = await res
  if (r.status !== 422) return r
  let body: unknown
  try {
    body = await r.clone().json()
  } catch {
    return r
  }
  if (!isObj(body) || 'part' in body) return r
  const field = typeof body.field === 'string' ? body.field : ''
  const neutral = NEUTRAL_OF_LLAMA[field] ?? field
  return reply(422, {
    ...body,
    ...(field === '' ? {} : { field: neutral }),
    part: NEUTRAL_KEYS.includes(neutral) ? 'model' : engine,
    saved: body.saved ?? [],
  })
}

/** The section of the model profile page that holds its cards and the save bar,
 * the one the hidden h2 used to open (brief 121, MP121.6 retired the h2): the
 * outermost section around the Sampling and reasoning card's heading. Null
 * until the read drew it. */
export function queryProfileSettings(main: HTMLElement): HTMLElement | null {
  const heading = within(main).queryByRole('heading', {
    name: en('model-sampling-card'),
  })
  let found: HTMLElement | null = null
  for (let el = heading; el !== null && el !== main; el = el.parentElement)
    if (el.tagName === 'SECTION') found = el
  return found
}

export function profileSettings(main: HTMLElement): HTMLElement {
  const found = queryProfileSettings(main)
  if (found === null)
    throw new Error('the model profile settings are not drawn')
  return found
}

/** The id of the two-form profile `profileDocument` builds. */
export const DOCUMENT_ID = '5e1a6831'

/** One form of `profileDocument`'s `forms`. */
export function llamaForm(
  values: Record<string, string> = {},
  extra: Record<string, unknown> = {},
) {
  return {
    available: true,
    values: {
      model: '/var/lib/private-ai/.llama.cpp/models/Swift-Qwen4-Q8_0.gguf',
      'n-predict': '2048',
      ...values,
    },
    projectUrl: 'https://huggingface.co/org/swift',
    origin: null,
    ...extra,
  }
}

export function strataForm(
  values: Record<string, string> = {},
  extra: Record<string, unknown> = {},
) {
  return {
    available: true,
    values: {
      pack: '/var/lib/private-ai/strata/packs/swift',
      native: '/var/lib/private-ai/strata/models/swift.gguf',
      ...values,
    },
    ...extra,
  }
}

/**
 * GET /api/profiles/model/{id}/document as a profile on both engines (brief
 * 121, the contract's NB7 section): the record's neutral `values`, a llama.cpp
 * and a Strata form. `extra` replaces top-level members, so a test passes
 * `forms: {'llama.cpp': null, strata: strataForm()}` for a Strata-only profile.
 */
export function profileDocument(extra: Record<string, unknown> = {}) {
  return {
    id: DOCUMENT_ID,
    name: 'Swift-Qwen4',
    values: { temperature: '0.6', 'top-k': '20' },
    tags: [],
    revision: 'doc-r1',
    usedBy: [] as string[],
    shadows: [] as unknown[],
    forms: { 'llama.cpp': llamaForm(), strata: strataForm() },
    ...extra,
  }
}

async function withName(
  id: string,
  res: Promise<Response> | Response,
): Promise<Response> {
  const r = await res
  if (!r.ok) return r
  let body: unknown
  try {
    body = await r.clone().json()
  } catch {
    return r
  }
  if (typeof body !== 'object' || body === null || Array.isArray(body)) return r
  if ('name' in body) return r
  return reply(r.status, { ...body, name: id })
}

/** Stubs fetch with a fake bff; returns the calls it saw. */
/** The step of each range of GET /api/gateway/speeds (brief 136). */
const SPEED_STEPS: Record<string, number> = {
  '5m': 5,
  '1h': 5,
  '4h': 20,
  '24h': 120,
  '7d': 900,
  '30d': 3600,
  '1y': 86400,
}

export function fakeBff(options: BffOptions = {}) {
  const calls: Call[] = []
  // The real requests to a model profile's `/document` route (brief 121).
  const documents: Call[] = []
  // The engine the last document read of a profile came from, so a save that
  // names no form (only `values`) is translated for that engine.
  const engineOf = new Map<string, string>()
  // The rows each pool last answered, for the names read (28 V2a).
  const answered: Partial<Record<PoolKind, Promise<NamedRow[]>>> = {}
  // A pool's rows for the names read: an array as given, a function's as the
  // route last answered them, the defaults before it answers.
  const rowsOf = (
    kind: PoolKind,
    option: unknown,
    fallback: NamedRow[],
  ): Promise<NamedRow[]> => {
    if (option === undefined) return Promise.resolve(fallback)
    if (Array.isArray(option)) return Promise.resolve(option as NamedRow[])
    return answered[kind] ?? Promise.resolve(fallback)
  }
  // What GET /api/instances answers from now on (setInstances changes it).
  let instances = options.instances
  // The reads of GET /api/gateway/enabled so far (brief 62 GE.1).
  let gatewayReads = 0
  const fetch = vi.fn<typeof globalThis.fetch>((input, init) => {
    const url =
      input instanceof Request
        ? input.url
        : String(input instanceof URL ? input.href : input)
    const path = url.replace(/^https?:\/\/[^/]+/, '')
    const method = (
      init?.method ?? (input instanceof Request ? input.method : 'GET')
    ).toUpperCase()
    let body: unknown = undefined
    if (typeof init?.body === 'string') {
      try {
        body = JSON.parse(init.body)
      } catch {
        body = init.body
      }
    }
    const docRoute = /^\/api\/profiles\/model\/([^/]+)\/document$/.exec(path)
    if (docRoute) {
      const id = decodeURIComponent(docRoute[1]!)
      const oldPath = `/api/profiles/model/${docRoute[1]}`
      documents.push({ method, path, body })
      if (method === 'PUT') {
        const engine = engineOf.get(id) ?? 'llama.cpp'
        const oldBody = oldSaveBody(body, engine)
        calls.push({ method, path: oldPath, body: oldBody, via: 'document' })
        const n = calls.filter(
          (c) => c.method === 'PUT' && c.path === oldPath,
        ).length
        if (options.modelDocumentSave)
          return Promise.resolve(options.modelDocumentSave(body, id, n, init))
        return Promise.resolve(
          documentRefusal(
            options.modelProfileSave
              ? options.modelProfileSave(oldBody, id, n, init)
              : reply(200, { revision: 'r2', running: false }),
            engine,
          ),
        )
      }
      if (method === 'GET') {
        calls.push({ method, path: oldPath, body, via: 'document' })
        const n = documents.filter(
          (c) => c.method === 'GET' && c.path === path,
        ).length
        const read = options.modelDocument
          ? Promise.resolve(options.modelDocument(id, n, init))
          : documentReply(
              options.modelProfile
                ? options.modelProfile(id, init)
                : reply(200, modelProfileDoc({}, { id })),
            )
        return withName(
          id,
          read.then(async (r) => {
            try {
              const b: unknown = await r.clone().json()
              if (isObj(b) && isObj(b.forms))
                engineOf.set(
                  id,
                  b.forms['llama.cpp'] === null && isObj(b.forms.strata)
                    ? 'strata'
                    : 'llama.cpp',
                )
            } catch {
              // not a JSON body: nothing to learn
            }
            return r
          }),
        )
      }
    }
    calls.push({ method, path, body })
    const route = `${method} ${path}`
    if (route === 'GET /api/session') {
      const s = options.session ?? 'signed-in'
      if (s === 'signed-in')
        return Promise.resolve(reply(200, { user: 'alice' }))
      if (s === 'signed-out')
        return Promise.resolve(
          reply(401, { key: 'session-required', args: [] }),
        )
      return answer(s, init)
    }
    if (route === 'POST /api/session')
      return answer(
        options.signIn ?? (() => reply(200, { user: 'alice' })),
        init,
      )
    if (route === 'DELETE /api/session')
      return answer(options.signOut ?? (() => reply(204)), init)
    if (route === 'GET /api/version') {
      const v = options.version
      // An object is the body of the 200, as the instances array and the node
      // are; the default carries no host name (see `version` above).
      if (v === undefined)
        return Promise.resolve(reply(200, { version: '2.99.0', os: OS }))
      if (typeof v === 'function' || v instanceof Response)
        return answer(v, init)
      return Promise.resolve(reply(200, v))
    }
    if (route === 'GET /api/node') {
      const n = options.node
      // A test that never asked about the host gets the rejection of an unknown
      // route, so its nav label and its heading stay "Instances" (13 N.4).
      if (n === undefined)
        return Promise.reject(new TypeError(`unexpected ${route}`))
      // An object is the body of the 200, as the instances array is.
      if (typeof n === 'function' || n instanceof Response)
        return answer(n, init)
      return Promise.resolve(reply(200, n))
    }
    if (route === 'GET /api/settings') {
      const v = options.settings
      if (v === undefined)
        return Promise.reject(new TypeError(`unexpected ${route}`))
      if (typeof v === 'function' || v instanceof Response)
        return answer(v, init)
      return Promise.resolve(reply(200, v))
    }
    if (route === 'GET /api/node/interfaces') {
      const i = options.interfaces
      if (i === undefined) return Promise.resolve(reply(200, INTERFACES))
      return answer(i, init)
    }
    if (route === 'GET /api/gateway/enabled') {
      gatewayReads += 1
      // The first read is the nav's (62 GE.1): `navGateway` answers it. The
      // live traffic window has no nav (134 LT134.6): every read is the page's.
      const g =
        gatewayReads === 1 && window.location.hash !== '#/traffic'
          ? options.navGateway
          : options.gatewayEnabled
      if (g === undefined) {
        const s = options.settings
        const unit =
          typeof s === 'object' && s !== null && 'gateway' in s
            ? (s as { gateway: unknown }).gateway
            : SETTINGS.gateway
        return Promise.resolve(reply(200, unit))
      }
      return answer(g, init)
    }
    if (route === 'PUT /api/gateway/enabled') {
      const p = options.gatewayPut
      if (p === undefined)
        return Promise.reject(new TypeError(`unexpected ${route}`))
      return answer(p, init)
    }
    if (route === 'GET /api/gateway/keys') {
      const k = options.gatewayKeys
      if (k === undefined)
        return Promise.reject(new TypeError(`unexpected ${route}`))
      return answer(k, init)
    }
    if (route === 'GET /api/gateway/traffic') {
      if (options.gatewayTraffic !== undefined)
        return answer(options.gatewayTraffic, init)
      const s = fakeStream()
      const r = s.respond(init)
      s.send(trafficEvent({ traffic: [], engines: [] }))
      return Promise.resolve(r)
    }
    if (method === 'GET' && path.startsWith('/api/gateway/speeds?')) {
      const r = options.gatewaySpeeds
      if (r !== undefined) return answer(r, init)
      const range = /[?&]range=([^&]+)/.exec(path)?.[1] ?? '5m'
      const step = SPEED_STEPS[range] ?? 5
      return Promise.resolve(
        reply(200, { range, step, start: 0, configurations: [] }),
      )
    }
    if (route === 'GET /api/gateway/speeds/configurations') {
      const r = options.gatewaySpeedsList
      if (r !== undefined) return answer(r, init)
      return Promise.resolve(reply(200, { configurations: [] }))
    }
    if (route === 'GET /api/gateway/routes') {
      const r = options.gatewayRoutes
      if (r === undefined)
        return Promise.reject(new TypeError(`unexpected ${route}`))
      return answer(r, init)
    }
    if (route === 'POST /api/gateway/keys') {
      const c = options.gatewayKeyCreate
      if (c === undefined)
        return Promise.reject(new TypeError(`unexpected ${route}`))
      return answer(c, init)
    }
    if (method === 'DELETE' && /^\/api\/gateway\/keys\/[^/]+$/.test(path)) {
      const d = options.gatewayKeyDelete
      if (d === undefined)
        return Promise.reject(new TypeError(`unexpected ${route}`))
      return answer(d, init)
    }
    if (method === 'PUT' && /^\/api\/settings\/[^/]+$/.test(path)) {
      const p = options.settingsPut
      if (p === undefined)
        return Promise.reject(new TypeError(`unexpected ${route}`))
      return answer(p, init)
    }
    if (route === 'GET /api/node/devices') {
      const d = options.devices
      // A test that never asked about the GPUs gets the rejection of an unknown
      // route: the page sees GD1.7's failure, and every other card is as today.
      if (d === undefined)
        return Promise.reject(new TypeError(`unexpected ${route}`))
      if (typeof d === 'function' || d instanceof Response)
        return answer(d, init)
      return Promise.resolve(reply(200, d))
    }
    if (route === 'GET /api/node/metrics') {
      const m = options.metrics
      if (m === undefined) return Promise.resolve(reply(200, METRICS))
      if (typeof m === 'function' || m instanceof Response)
        return answer(m, init)
      return Promise.resolve(reply(200, m))
    }
    if (method === 'GET' && path.startsWith('/api/node/metrics/history?')) {
      const m = options.metricsHistory
      if (m === undefined) return Promise.resolve(reply(200, HISTORY))
      if (typeof m === 'function' || m instanceof Response)
        return answer(m, init)
      return Promise.resolve(reply(200, m))
    }
    if (route === 'GET /api/hf/account') {
      const a = options.hfAccount ?? HF_ACCOUNT
      if (typeof a === 'function' || a instanceof Response)
        return answer(a, init)
      return Promise.resolve(reply(200, a))
    }
    if (route === 'DELETE /api/hf/account')
      return answer(
        options.hfDisconnect ?? (() => reply(200, { revoked: true })),
        init,
      )
    if (route === 'POST /api/hf/account')
      return answer(options.hfConnect ?? (() => reply(202, HF_FLOW)), init)
    if (route === 'DELETE /api/hf/account/flow')
      return answer(options.hfCancel ?? (() => reply(204)), init)
    if (route === 'GET /api/instances') {
      const i = instances ?? INSTANCES
      if (Array.isArray(i)) return Promise.resolve(reply(200, i))
      return answer(i, init)
    }
    if (route === 'POST /api/instances') {
      const n = calls.filter(
        (c) => c.method === 'POST' && c.path === '/api/instances',
      ).length
      return Promise.resolve(
        options.instanceCreate
          ? options.instanceCreate(body, n, init)
          : reply(201, { id: (body as { id?: string })?.id ?? '' }),
      )
    }
    const instanceDelete = /^DELETE \/api\/instances\/([^/]+)$/.exec(route)
    if (instanceDelete) {
      const id = decodeURIComponent(instanceDelete[1]!)
      const n = calls.filter(
        (c) => c.method === 'DELETE' && c.path === path,
      ).length
      return Promise.resolve(
        options.instanceDelete
          ? options.instanceDelete(id, n, init)
          : reply(204),
      )
    }
    if (route === 'GET /api/profiles/model') {
      const p = options.modelProfiles ?? MODEL_PROFILES
      // NB7: every row carries `engines`; a fixture row of the older shape gets
      // the one entry its `engine` and `engineAvailable` name (brief 121). The
      // retired `engine`, `engineAvailable` and `enabled` are never sent
      // (MP121.17) unless the test asks for the rows as given.
      if (Array.isArray(p))
        return Promise.resolve(
          reply(
            200,
            p.map((row) => {
              if (options.modelProfilesRaw === true || !isObj(row)) return row
              const sent: Record<string, unknown> = { ...row }
              if (sent.engines === undefined && typeof sent.engine === 'string')
                sent.engines = [
                  { id: sent.engine, available: sent.engineAvailable },
                ]
              delete sent.engine
              delete sent.engineAvailable
              delete sent.enabled
              return sent
            }),
          ),
        )
      return track(answered, 'model', answer(p, init), 'list')
    }
    // Brief 48, CM6: a Hugging Face download starts as a job (202), and the
    // jobs are read back (200).
    if (route === 'GET /api/downloads') {
      const d = options.downloads ?? { jobs: [] }
      if (d instanceof Response || typeof d === 'function')
        return answer(d, init)
      return Promise.resolve(reply(200, d))
    }
    if (route === 'POST /api/downloads') {
      const n = calls.filter(
        (c) => c.method === 'POST' && c.path === '/api/downloads',
      ).length
      return Promise.resolve(
        options.downloadStart
          ? options.downloadStart(body, n, init)
          : reply(202, { job: 'dl00000001' }),
      )
    }
    // Brief 48, CM7b: a cancel or a discard of one job (the query is part of
    // the path the fake sees).
    if (
      method === 'DELETE' &&
      /^\/api\/downloads\/[^/?]+(\?discard=1)?$/.test(path)
    ) {
      const a = path.endsWith('?discard=1')
        ? options.downloadDiscard
        : options.downloadCancel
      return answer(a ?? reply(204), init)
    }
    // Brief 99.3 and 99.10: the scan of one llama.cpp model profile (the query is
    // part of the path) and the start of a prepare (202 as a download job).
    if (method === 'GET' && path.startsWith('/api/strata/scan?')) {
      if (!options.strataScan)
        return Promise.reject(new TypeError(`unexpected ${route}`))
      const profile =
        new URLSearchParams(path.split('?')[1]).get('profile') ?? ''
      const n = calls.filter(
        (c) => c.method === 'GET' && c.path.startsWith('/api/strata/scan?'),
      ).length
      return Promise.resolve(options.strataScan(profile, n))
    }
    if (route === 'POST /api/strata/prepare') {
      // MP121.17: `name` left the body; the bff answers it `downloads-malformed`.
      if (isObj(body) && 'name' in body)
        return Promise.resolve(
          reply(400, { key: 'downloads-malformed', args: [] }),
        )
      const n = calls.filter((c) => c.path === '/api/strata/prepare').length
      return Promise.resolve(
        options.strataPrepare
          ? options.strataPrepare(body, n)
          : reply(202, { job: 'pr00000001' }),
      )
    }
    // Brief 22, 22 P.4: the models folder the picker reads. The rows answer 200
    // as the bff spells them; a test names the reply for a failure, an empty
    // folder, an unreadable folder or a truncated walk.
    if (route === 'GET /api/node/model-files') {
      const p = options.modelFiles ?? MODEL_FILES
      if (Array.isArray(p))
        return Promise.resolve(reply(200, modelFilesBody(p)))
      return answer(p, init)
    }
    // Brief 22, 22 P.8: the quants of one Hugging Face repo. The rows answer 200
    // as the bff spells them; a test names the reply for a refusal. The query
    // string is part of the route, so a listing sent without a `repo` is the
    // rejection of an unknown route, and the repo the page encodes is the
    // test's to read off `calls`.
    // Brief 38, 38 H.1: the repositories a query finds.
    if (/^GET \/api\/hf\/search\?/.test(route)) {
      const f = options.hfSearch
      if (f === undefined)
        return Promise.resolve(
          reply(404, { error: 'not-found', message: 'No such route' }),
        )
      if (f instanceof Response || typeof f === 'function')
        return answer(f, init)
      return Promise.resolve(reply(200, f))
    }
    if (/^GET \/api\/hf\/files\?/.test(route)) {
      const f = options.hfFiles ?? HF_FILES
      if (Array.isArray(f)) return Promise.resolve(reply(200, hfFilesBody(f)))
      return answer(f, init)
    }
    // Brief 22, 22 C.5: the create. 201 carries the id, as the bff does.
    if (route === 'POST /api/profiles/model') {
      const n = calls.filter(
        (c) => c.method === 'POST' && c.path === '/api/profiles/model',
      ).length
      return Promise.resolve(
        options.modelProfileCreate
          ? options.modelProfileCreate(body, n, init)
          : reply(201, { id: createdId(body) }),
      )
    }
    // 28 V1e: the names of the three pools in one answer. The answer follows
    // the pools the test names, so the names a page reads match its rows.
    if (route === 'GET /api/profiles/names') {
      const n = options.profileNames
      if (n !== undefined && (typeof n === 'function' || n instanceof Response))
        return answer(n, init)
      if (n !== undefined) return Promise.resolve(reply(200, n))
      return Promise.all([
        rowsOf('server', options.serverProfiles, SERVER_PROFILES),
        rowsOf('model', options.modelProfiles, MODEL_PROFILES),
        rowsOf('instance', options.instanceProfiles, []),
      ]).then(([servers, models, instances]) =>
        reply(200, {
          server: nameMap(
            servers,
            instances.flatMap((i) => (i.server ? [i.server] : [])),
          ),
          instance: nameMap(
            instances,
            [...servers, ...models].flatMap((r) => r.usedBy ?? []),
          ),
          model: nameMap(
            models,
            instances.flatMap((i) => i.models ?? []),
          ),
        }),
      )
    }
    if (route === 'GET /api/profiles/server') {
      const p = options.serverProfiles ?? SERVER_PROFILES
      if (Array.isArray(p)) return Promise.resolve(reply(200, p))
      return track(answered, 'server', answer(p, init), 'list')
    }
    // Brief 26, section 0: the instance profile pool. A test that names no
    // rows gets the rejection of an unknown route, so a page that never lists
    // instance profiles sees nothing, as the node's and the devices' routes do.
    if (route === 'GET /api/profiles/instance') {
      const p = options.instanceProfiles
      if (p === undefined)
        return Promise.reject(new TypeError(`unexpected ${route}`))
      if (Array.isArray(p)) return Promise.resolve(reply(200, { rows: p }))
      return track(answered, 'instance', answer(p, init), 'rows')
    }
    if (route === 'GET /api/engines') {
      const e = options.engines ?? ENGINES_ONE
      if (Array.isArray(e)) return Promise.resolve(reply(200, e))
      return answer(e, init)
    }
    if (route === 'POST /api/profiles/server') {
      const n = calls.filter(
        (c) => c.method === 'POST' && c.path === '/api/profiles/server',
      ).length
      return Promise.resolve(
        options.serverProfileCreate
          ? options.serverProfileCreate(body, n, init)
          : reply(201, { id: createdId(body) }),
      )
    }
    if (route === 'POST /api/profiles/instance') {
      const n = calls.filter(
        (c) => c.method === 'POST' && c.path === '/api/profiles/instance',
      ).length
      return Promise.resolve(
        options.instanceProfileCreate
          ? options.instanceProfileCreate(body, n, init)
          : reply(201, { id: createdId(body) }),
      )
    }
    // The writes of the profile's page (brief 26, 26.6 and 26.8;
    // fe/briefs/api-contract.md IP4): each answers the affected answer, with
    // nothing running, so a test that says nothing sees a write that worked and
    // no restart offer. They come before the profile's own DELETE, whose path
    // is a prefix of the model remove's.
    const instanceProfileServerPut =
      /^PUT \/api\/profiles\/instance\/([^/]+)\/server$/.exec(route)
    if (instanceProfileServerPut) {
      const n = calls.filter(
        (c) => c.method === 'PUT' && c.path === path,
      ).length
      return Promise.resolve(
        options.instanceProfileServerSet
          ? options.instanceProfileServerSet(body, n, init)
          : reply(200, { running: [], notConverged: [] }),
      )
    }
    const instanceProfileModelPost =
      /^POST \/api\/profiles\/instance\/([^/]+)\/models$/.exec(route)
    if (instanceProfileModelPost) {
      const n = calls.filter(
        (c) => c.method === 'POST' && c.path === path,
      ).length
      return Promise.resolve(
        options.instanceProfileModelAdd
          ? options.instanceProfileModelAdd(body, n, init)
          : reply(201, { running: [], notConverged: [] }),
      )
    }
    const instanceProfileModelDelete =
      /^DELETE \/api\/profiles\/instance\/([^/]+)\/models\/(.+)$/.exec(route)
    if (instanceProfileModelDelete) {
      const profile = decodeURIComponent(instanceProfileModelDelete[1]!)
      const model = decodeURIComponent(instanceProfileModelDelete[2]!)
      const n = calls.filter(
        (c) => c.method === 'DELETE' && c.path === path,
      ).length
      return Promise.resolve(
        options.instanceProfileModelRemove
          ? options.instanceProfileModelRemove(profile, model, n, init)
          : reply(200, { running: [], notConverged: [] }),
      )
    }
    // The switch of one entry (brief 96, 35c): its own route, matched before
    // the entry route below, whose model part would take the `/enabled` suffix.
    const instanceProfileEntryEnabled =
      /^PUT \/api\/profiles\/instance\/([^/]+)\/models\/([^/]+)\/enabled$/.exec(
        route,
      )
    if (instanceProfileEntryEnabled) {
      const profile = decodeURIComponent(instanceProfileEntryEnabled[1]!)
      const entry = decodeURIComponent(instanceProfileEntryEnabled[2]!)
      const n = calls.filter(
        (c) => c.method === 'PUT' && c.path === path,
      ).length
      return Promise.resolve(
        options.instanceProfileEntryEnabled
          ? options.instanceProfileEntryEnabled(body, profile, entry, n, init)
          : reply(200, { running: [], notConverged: [] }),
      )
    }
    // The model entry of a profile (brief 26, 26.9 to 26.11): its read answers
    // the placement keys of the pair, its save carries a revision (IP4: the
    // one write of the instance profile routes that does).
    const instanceProfileModelEntry =
      /^(GET|PUT) \/api\/profiles\/instance\/([^/]+)\/models\/(.+)$/.exec(route)
    if (instanceProfileModelEntry) {
      const method = instanceProfileModelEntry[1]!
      const profile = decodeURIComponent(instanceProfileModelEntry[2]!)
      const model = decodeURIComponent(instanceProfileModelEntry[3]!)
      const n = calls.filter(
        (c) => c.method === method && c.path === path,
      ).length
      if (method === 'GET') {
        return answer(
          options.instanceProfileModelEntry
            ? () => options.instanceProfileModelEntry!(profile, model, n, init)
            : () => reply(200, instanceProfileModelEntryDoc()),
          init,
        )
      }
      return Promise.resolve(
        options.instanceProfileModelSave
          ? options.instanceProfileModelSave(body, profile, model, n, init)
          : reply(200, {
              revision: `r-entry-${n}`,
              running: [],
              notConverged: [],
            }),
      )
    }
    // The profile's own page (brief 26 section 3) is a later slice: the
    // default is the manager's refusal of an id the pool has not got, so a
    // test that lands on the address sees a page, not a network failure.
    const instanceProfileRead = /^GET \/api\/profiles\/instance\/([^/]+)$/.exec(
      route,
    )
    if (instanceProfileRead) {
      return withName(
        decodeURIComponent(instanceProfileRead[1]!),
        answer(
          options.instanceProfile ??
            (() => reply(404, { key: 'no-instance-profile-named', args: [] })),
          init,
        ),
      )
    }
    const instanceProfileDelete =
      /^DELETE \/api\/profiles\/instance\/([^/]+)$/.exec(route)
    if (instanceProfileDelete) {
      const id = decodeURIComponent(instanceProfileDelete[1]!)
      const n = calls.filter(
        (c) => c.method === 'DELETE' && c.path === path,
      ).length
      return Promise.resolve(
        options.instanceProfileDelete
          ? options.instanceProfileDelete(id, n, init)
          : reply(204),
      )
    }
    const serverProfileDelete =
      /^DELETE \/api\/profiles\/server\/([^/]+)$/.exec(route)
    if (serverProfileDelete) {
      const id = decodeURIComponent(serverProfileDelete[1]!)
      const n = calls.filter(
        (c) => c.method === 'DELETE' && c.path === path,
      ).length
      return Promise.resolve(
        options.serverProfileDelete
          ? options.serverProfileDelete(id, n, init)
          : reply(204),
      )
    }
    const modelProfileFiles =
      /^GET \/api\/profiles\/model\/([^/]+)\/files$/.exec(route)
    if (modelProfileFiles) {
      const a = options.modelProfileFiles ?? reply(200, { files: [] })
      return Promise.resolve(typeof a === 'function' ? a(init) : a)
    }
    const modelProfileDeleteFiles =
      /^DELETE \/api\/profiles\/model\/([^/?]+)\?files=([^&]*)$/.exec(route)
    if (modelProfileDeleteFiles) {
      const id = decodeURIComponent(modelProfileDeleteFiles[1]!)
      const files = decodeURIComponent(modelProfileDeleteFiles[2]!)
      const n = calls.filter(
        (c) => c.method === 'DELETE' && c.path === path,
      ).length
      return Promise.resolve(
        options.modelProfileDeleteWithFiles
          ? options.modelProfileDeleteWithFiles(id, files, n, init)
          : reply(200, {
              running: [],
              notConverged: [],
              removed: [],
              kept: [],
              failed: [],
              outside: [],
            }),
      )
    }
    const modelProfileDelete = /^DELETE \/api\/profiles\/model\/([^/]+)$/.exec(
      route,
    )
    if (modelProfileDelete) {
      const id = decodeURIComponent(modelProfileDelete[1]!)
      const n = calls.filter(
        (c) => c.method === 'DELETE' && c.path === path,
      ).length
      return Promise.resolve(
        options.modelProfileDelete
          ? options.modelProfileDelete(id, n, init)
          : reply(204),
      )
    }
    // `?engine=` names the form whose file is read (MP121.16); without it, the
    // llama.cpp one.
    const modelInfo =
      /^GET \/api\/profiles\/model\/([^/]+)\/model-info(\?engine=(llama\.cpp|strata))?$/.exec(
        route,
      )
    if (modelInfo) {
      // Only a test that names no `modelInfo` gets the default: a test that
      // names a literal `null`, an array or a string body means that body, so
      // the shape checks of 19 G.1 are testable.
      const m = options.modelInfo === undefined ? MODEL_INFO : options.modelInfo
      // An object is the body of the 200, as the device probe's is.
      if (typeof m === 'function' || m instanceof Response)
        return answer(m, init)
      return Promise.resolve(reply(200, m))
    }
    // Slice IP5 (IP5.1, IP5.5): the model profile's on/off switch is gone, and
    // with it PUT /api/profiles/model/{id}/enabled. The route answers 404, so a
    // page that still sends it shows the call rather than a network failure.
    if (/^PUT \/api\/profiles\/model\/[^/]+\/enabled$/.test(route)) {
      return Promise.resolve(
        reply(404, { error: 'not-found', message: 'No such route' }),
      )
    }
    // Brief 31 (MT2): the tags of one model profile, the whole list in the body.
    // A write that writes no pool file answers 204, so the page keeps its form.
    const modelProfileTags = /^PUT \/api\/profiles\/model\/([^/]+)\/tags$/.exec(
      route,
    )
    if (modelProfileTags) {
      const id = decodeURIComponent(modelProfileTags[1]!)
      const n = calls.filter(
        (c) => c.method === 'PUT' && c.path.endsWith('/tags'),
      ).length
      return Promise.resolve(
        options.modelProfileTags
          ? options.modelProfileTags(body, id, n, init)
          : reply(204),
      )
    }
    // 28 V1b, V2d: a profile's rename, `{"name"}` in. A server or instance
    // profile answers 204, a model profile the affected answer.
    const profileRename =
      /^PUT \/api\/profiles\/(server|instance|model)\/([^/]+)\/name$/.exec(
        route,
      )
    if (profileRename) {
      const kind = profileRename[1] as 'server' | 'instance' | 'model'
      const id = decodeURIComponent(profileRename[2]!)
      const n = calls.filter(
        (c) => c.method === 'PUT' && c.path === path,
      ).length
      return Promise.resolve(
        options.profileRename
          ? options.profileRename(kind, body, id, n, init)
          : kind === 'model'
            ? reply(200, { running: [], notConverged: [] })
            : reply(204),
      )
    }
    // MP121.17: the per-engine document and save are retired (404 `unknown-route`
    // from the bff, the manager not asked). The call stays in the log, so a page
    // that still sends one fails loudly; `/document` above is the only way to the
    // `modelProfile` and `modelProfileSave` options.
    if (/^(GET|PUT) \/api\/profiles\/model\/[^/?]+$/.test(route)) {
      return Promise.resolve(reply(404, { key: 'unknown-route', args: [] }))
    }
    // MP121.15: one form of a model profile is removed.
    const modelForm =
      /^DELETE \/api\/profiles\/model\/([^/]+)\/forms\/([^/?]+)$/.exec(route)
    if (modelForm) {
      const id = decodeURIComponent(modelForm[1]!)
      const engine = decodeURIComponent(modelForm[2]!)
      const n = calls.filter(
        (c) => c.method === 'DELETE' && c.path === path,
      ).length
      return Promise.resolve(
        options.modelFormDelete
          ? options.modelFormDelete(id, engine, n, init)
          : reply(200, { running: [], notConverged: [] }),
      )
    }
    const serverProfileRead = /^GET \/api\/profiles\/server\/([^/]+)$/.exec(
      route,
    )
    if (serverProfileRead) {
      const id = decodeURIComponent(serverProfileRead[1]!)
      return withName(
        id,
        options.serverProfile
          ? options.serverProfile(id, init)
          : reply(200, serverProfileDoc()),
      )
    }
    const serverProfileSave = /^PUT \/api\/profiles\/server\/([^/]+)$/.exec(
      route,
    )
    if (serverProfileSave) {
      const n = calls.filter(
        (c) => c.method === 'PUT' && c.path === path,
      ).length
      return Promise.resolve(
        options.serverProfileSave
          ? options.serverProfileSave(body, n, init)
          : reply(200, { revision: 'r-2', running: false }),
      )
    }
    // The instance's server profile (brief 16, 16 17d.7). This is matched
    // BEFORE the instance's Server form below, whose test (`path.endsWith
    // ('/server')`) fits this path too.
    const instanceServerProfile =
      /^PUT \/api\/instances\/([^/]+)\/profiles\/server$/.exec(route)
    if (instanceServerProfile) {
      const id = decodeURIComponent(instanceServerProfile[1]!)
      const n = calls.filter(
        (c) =>
          c.method === 'PUT' &&
          /^\/api\/instances\/[^/]+\/profiles\/server$/.test(c.path),
      ).length
      return Promise.resolve(
        options.instanceServerProfile
          ? options.instanceServerProfile(body, id, n, init)
          : reply(200, { running: false }),
      )
    }
    const server = /^GET \/api\/instances\/([^/]+)\/server$/.exec(route)
    if (server) {
      const id = decodeURIComponent(server[1]!)
      return Promise.resolve(
        options.server ? options.server(id, init) : reply(200, serverDoc()),
      )
    }
    if (/^PUT \/api\/instances\/[^/]+\/server$/.test(route)) {
      const n = calls.filter(
        (c) => c.method === 'PUT' && c.path.endsWith('/server'),
      ).length
      return Promise.resolve(
        options.save
          ? options.save(body, n, init)
          : reply(200, { revision: 'r-2', running: false }),
      )
    }
    const run = /^POST \/api\/instances\/([^/]+)\/(start|stop|restart)$/.exec(
      route,
    )
    if (run) {
      const n = calls.filter((c) =>
        /^\/api\/instances\/[^/]+\/(start|stop|restart)$/.test(c.path),
      ).length
      const action = run[2] as 'start' | 'stop' | 'restart'
      return Promise.resolve(
        options.run
          ? options.run(action, decodeURIComponent(run[1]!), n, init)
          : reply(204),
      )
    }
    const turns =
      /^PUT \/api\/instances\/([^/]+)\/(start-on-request|turns)$/.exec(route)
    if (turns) {
      const id = decodeURIComponent(turns[1]!)
      const n = calls.filter(
        (c) => c.method === 'PUT' && c.path.endsWith(`/${turns[2]}`),
      ).length
      if (turns[2] === 'turns')
        return Promise.resolve(
          options.turns ? options.turns(body, id, n) : reply(204),
        )
      const enabled = (body as { enabled?: unknown } | undefined)?.enabled
      return Promise.resolve(
        options.startOnRequest
          ? options.startOnRequest(body, id, n)
          : reply(200, { enabled }),
      )
    }
    const boot = /^(GET|PUT) \/api\/instances\/([^/]+)\/boot$/.exec(route)
    if (boot) {
      const id = decodeURIComponent(boot[2]!)
      const n = calls.filter(
        (c) => c.method === boot[1] && c.path.endsWith('/boot'),
      ).length
      if (boot[1] === 'GET')
        return Promise.resolve(
          options.boot?.read
            ? options.boot.read(id, n, init)
            : reply(200, { enabled: false }),
        )
      const enabled = (body as { enabled?: unknown } | undefined)?.enabled
      return Promise.resolve(
        options.boot?.write
          ? options.boot.write(body, id, n, init)
          : reply(200, { enabled }),
      )
    }
    const instanceTags = /^PUT \/api\/instances\/([^/]+)\/tags$/.exec(route)
    if (instanceTags) {
      const id = decodeURIComponent(instanceTags[1]!)
      const n = calls.filter(
        (c) => c.method === 'PUT' && c.path.endsWith('/tags'),
      ).length
      return Promise.resolve(
        options.instanceTags
          ? options.instanceTags(body, id, n, init)
          : reply(204),
      )
    }
    const instanceLabel = /^PUT \/api\/instances\/([^/]+)\/label$/.exec(route)
    if (instanceLabel) {
      const id = decodeURIComponent(instanceLabel[1]!)
      const n = calls.filter(
        (c) => c.method === 'PUT' && c.path.endsWith('/label'),
      ).length
      return Promise.resolve(
        options.instanceLabel
          ? options.instanceLabel(body, id, n, init)
          : reply(204),
      )
    }
    // The instance page's two writes of brief 26 sections 6: the instance
    // profile switch (26.13) and the address (26.14). Both answer the affected
    // pair, so the default says nothing runs.
    const instanceProfileSwitch =
      /^PUT \/api\/instances\/([^/]+)\/profile$/.exec(route)
    if (instanceProfileSwitch) {
      const id = decodeURIComponent(instanceProfileSwitch[1]!)
      const n = calls.filter(
        (c) => c.method === 'PUT' && c.path.endsWith('/profile'),
      ).length
      return Promise.resolve(
        options.instanceProfileSwitch
          ? options.instanceProfileSwitch(body, id, n, init)
          : reply(200, { running: [], notConverged: [] }),
      )
    }
    const instanceAddress = /^PUT \/api\/instances\/([^/]+)\/address$/.exec(
      route,
    )
    if (instanceAddress) {
      const id = decodeURIComponent(instanceAddress[1]!)
      const n = calls.filter(
        (c) => c.method === 'PUT' && c.path.endsWith('/address'),
      ).length
      return Promise.resolve(
        options.instanceAddress
          ? options.instanceAddress(body, id, n, init)
          : reply(200, { running: [], notConverged: [] }),
      )
    }
    // An instance's model profiles (brief 16 slice 17e, served since 2d9a4c8):
    // the read, the write of `*`, and the write of one row.
    const instanceModels =
      /^GET \/api\/instances\/([^/]+)\/profiles\/model$/.exec(route)
    if (instanceModels) {
      const m = options.instanceModels ?? INSTANCE_MODELS
      // An object is the body of the 200, as the instances array is.
      if (typeof m === 'function' || m instanceof Response)
        return answer(m, init)
      return Promise.resolve(reply(200, m))
    }
    const instanceModelsAll =
      /^PUT \/api\/instances\/([^/]+)\/profiles\/model$/.exec(route)
    if (instanceModelsAll) {
      const id = decodeURIComponent(instanceModelsAll[1]!)
      const n = calls.filter(
        (c) =>
          c.method === 'PUT' &&
          /^\/api\/instances\/[^/]+\/profiles\/model$/.test(c.path),
      ).length
      return Promise.resolve(
        options.instanceModelsAll
          ? options.instanceModelsAll(body, id, n, init)
          : reply(200, { running: false }),
      )
    }
    const instanceModelsProfile =
      /^PUT \/api\/instances\/([^/]+)\/profiles\/model\/([^/]+)$/.exec(route)
    if (instanceModelsProfile) {
      const id = decodeURIComponent(instanceModelsProfile[1]!)
      const profile = decodeURIComponent(instanceModelsProfile[2]!)
      const n = calls.filter(
        (c) =>
          c.method === 'PUT' &&
          /^\/api\/instances\/[^/]+\/profiles\/model\/[^/]+$/.test(c.path),
      ).length
      if (options.instanceModelsProfile)
        return Promise.resolve(
          options.instanceModelsProfile(body, id, profile, n, init),
        )
      // The row as the word leaves it, by the rule of `pai_core::assign`, under
      // the `all` the read answers with.
      const served =
        options.instanceModels &&
        typeof options.instanceModels !== 'function' &&
        !(options.instanceModels instanceof Response)
          ? (options.instanceModels as Partial<InstanceModels>)
          : INSTANCE_MODELS
      const row = instanceModelRow(served.profiles ?? [], profile)
      const value = (body as { value?: InstanceModelRow['value'] })?.value
      const all = served.all ?? 'inherit'
      return Promise.resolve(
        reply(200, {
          effective: {
            ...row,
            value,
            viaAll: value === 'none',
            effective: assignEffective(
              value ?? 'none',
              row.enabled,
              all as InstanceModels['all'],
            ),
          },
          running: false,
        }),
      )
    }
    return Promise.reject(new TypeError(`unexpected ${route}`))
  })
  vi.stubGlobal('fetch', fetch)
  return {
    fetch,
    calls,
    /** The real requests to `/api/profiles/model/<id>/document` (brief 121). */
    documents,
    /** The calls to one route. */
    to(method: string, path: string): Call[] {
      return calls.filter((c) => c.method === method && c.path === path)
    },
    /** What GET /api/instances answers from the next read on. */
    setInstances(i: Instance[] | Answer) {
      instances = i
    },
  }
}

/**
 * The page has arrived: the focus is on its h1 and the document title names it.
 *
 * React writes both in a passive effect (PageHeading.tsx), and an async finder
 * resolves on the DOM mutation that puts the h1 in the tree, which is BEFORE
 * those effects run. On a loaded machine the effect lands a task later, so a
 * test that reads `document.activeElement` or `document.title` right after a
 * `findByRole` races it and goes red only in a full run. This polls what the
 * effects write, the way a visitor sees the page arrive.
 */
export async function arrived(h1: HTMLElement, title: string): Promise<void> {
  await waitFor(() => {
    expect(document.activeElement, 'the h1 takes the focus').toBe(h1)
    expect(document.title, 'the document title is the page').toBe(title)
  })
}

/**
 * Runs the passive effects React still holds from the last commit, before an
 * event whose handler sets a flag those effects read. A focus move is made by
 * such an effect (Settings.tsx, the `[read]` effect), and a pending one that
 * runs inside the click's render, after the handler set the flag, takes the
 * flag without moving the focus. `rerender` is RTL's, given as
 * `() => view.rerender(<App />)`: an act-wrapped render runs the pending
 * effects first, and the page does not read again on a re-render (it reads on
 * arrival only). `flushSync(() => {})` does not do it: with no update it
 * renders nothing, so the effects stay pending.
 */
export function flushEffects(rerender: () => void): void {
  rerender()
}

/**
 * Waits, bounded, until `check` passes, re-rendering the root before each try
 * (see flushEffects), so an effect still pending after the answer is run by
 * the try that needs its focus move. The wait ends on the condition, not on a
 * clock.
 */
export async function settled(
  rerender: () => void,
  check: () => void,
): Promise<void> {
  await waitFor(() => {
    rerender()
    check()
  })
}

/**
 * The app is quiet: the fake bff has seen no call for `idle` ms of real time.
 *
 * A page sends its own reads from effects that run AFTER the render its
 * elements appear in, so a count pinned as exact is only meaningful once the
 * app has stopped sending: on a loaded machine that is a task or two after the
 * async finder resolved, which is what this waits for. It returns as soon as
 * the calls stop growing, so a page that sent nothing costs `idle` ms.
 *
 * Pin a count that must NOT grow the same way: the quiet app is the evidence
 * that no read went out. A page that polls (the instance page's idle poll)
 * never goes quiet: settle its counts on the read that lands, not here.
 * Real timers only: under `vi.useFakeTimers()` the poll never runs.
 *
 * The window is measured on the clock, not by counting polls: `waitFor` also
 * re-runs the callback on every DOM mutation, so a burst of mutations would
 * end a counted window early.
 */
export async function quiet(
  bff: ReturnType<typeof fakeBff>,
  idle = 40,
): Promise<void> {
  const step = 5
  let last = -1
  let t = performance.now()
  await waitFor(
    () => {
      const n = bff.calls.length
      if (n !== last) {
        last = n
        t = performance.now()
      }
      expect(
        performance.now() - t,
        'the app has stopped sending reads',
      ).toBeGreaterThanOrEqual(idle)
    },
    { timeout: 2_000, interval: step },
  )
}

/**
 * The deepest element under `root` whose whole text (textContent, the spaces
 * folded) is `text`, or null. A sentence that holds a span or a time element
 * is matched by the whole sentence, and the brief's markup stays as it is.
 */
export function queryText(root: Element, text: string): HTMLElement | null {
  const hits = Array.from(root.querySelectorAll<HTMLElement>('*')).filter(
    (el) => (el.textContent ?? '').replace(/\s+/g, ' ').trim() === text,
  )
  // Ancestors come before their descendants in document order: the last hit
  // is the deepest.
  return hits.length > 0 ? hits[hits.length - 1]! : null
}

/** `queryText`, and the test fails when the text is not there. */
export function getText(root: Element, text: string): HTMLElement {
  const el = queryText(root, text)
  expect(el, `the text "${text}" is on the page`).not.toBeNull()
  return el!
}

/** `queryText`, waiting for the text to appear. */
export async function findText(
  root: Element,
  text: string,
): Promise<HTMLElement> {
  let found: HTMLElement | null = null
  await waitFor(() => {
    found = queryText(root, text)
    expect(found, `the text "${text}" is on the page`).not.toBeNull()
  })
  return found!
}

/** Puts the page on `hash` before it renders (no hashchange event). */
export function startAt(hash: string) {
  window.history.replaceState(null, '', `/${hash}`)
  // 23 K.5: the cards' open state is remembered in `pai-cards:*` keys of the
  // storage, which a jsdom file keeps from one test to the next: each test
  // starts on the defaults, as a first arrival does. The theme's key stays.
  try {
    for (const key of Object.keys(localStorage))
      if (key.startsWith('pai-cards:')) localStorage.removeItem(key)
  } catch {
    // No storage, nothing to forget.
  }
}

/** Moves the rendered page to `hash`, as a click on a link does. */
export function navigate(hash: string) {
  window.location.hash = hash
}

/** True when the element is not shown: absent, or under `hidden`. */
export function isHidden(el: Element | null): boolean {
  if (el === null || !el.isConnected) return true
  return el.closest('[hidden]') !== null
}

/** True when `a` comes before `b` in the document. */
export function before(a: Node, b: Node): boolean {
  return (a.compareDocumentPosition(b) & Node.DOCUMENT_POSITION_FOLLOWING) !== 0
}

/**
 * What the eye reads inside `root`: its text with the runs the reader says and
 * the eye does not (`.visually-hidden`) left out. 16 17f.3 puts
 * `instance-id-said` in a visually hidden span inside the tile's link, so a
 * link's `textContent` is not what the page shows.
 */
export function shownText(root: Node): string {
  let out = ''
  for (const node of Array.from(root.childNodes)) {
    if (node.nodeType === Node.TEXT_NODE) out += node.textContent ?? ''
    else if (
      node.nodeType === Node.ELEMENT_NODE &&
      !(node as Element).matches('.visually-hidden')
    )
      out += shownText(node)
  }
  return out.replace(/\s+/g, ' ').trim()
}

/**
 * The words of a list row's first cell that name the row: its text without the
 * muted engine line 22 D4.35 puts under the name. The id alone names the row's
 * controls (the designer's ruling of 2026-11-27, 22 D4.35), so a test that
 * looks a row up by its id, or compares the name it shows, drops that line.
 */
export function rowName(cell: Element): string {
  const copy = cell.cloneNode(true) as HTMLElement
  // 121 MP121.3: the forms' chips copied under the name are not the name either.
  for (const el of Array.from(copy.querySelectorAll('.muted, ul.chips')))
    el.remove()
  return shownText(copy)
}

/**
 * The name a reader says for `el`: its `aria-label` when it carries one, else
 * its text. jsdom applies no CSS, so a control the sheet gives two runs of
 * words, one for a wide width and one for a narrow one, reads doubled through
 * `textContent`, and an `aria-label` is what a reader says: the accessible name
 * is the contract, and WCAG 2.5.3 keeps the visible words inside it. (22 D4.30
 * review A1 gave the Save bar's Delete exactly that shape, and this helper was
 * written for it; the round's second review, D4, withdrew the short verb, so
 * that button names itself with its one full label and the two readings agree.)
 */
export function accName(el: Element): string {
  // `aria-labelledby` comes first, as in the accessible name computation: the
  // texts of the elements it names, in its order (brief 121 MP121.2).
  const ids = (el.getAttribute('aria-labelledby') ?? '').split(/\s+/)
  const named = ids
    .map((id) => (id === '' ? null : el.ownerDocument.getElementById(id)))
    .filter((n): n is HTMLElement => n !== null)
  const text =
    named.length > 0
      ? named.map((n) => n.textContent ?? '').join(' ')
      : (el.getAttribute('aria-label') ?? el.textContent ?? '')
  return text.replace(/\s+/g, ' ').trim()
}

/**
 * jsdom has no HTMLDialogElement.prototype.showModal or close. This stands in
 * for the browser's: showModal sets `open` (so the dialog is in the
 * accessibility tree and found by role) and marks it modal; close removes
 * `open` and fires `close`; Escape inside a modal dialog fires a cancelable
 * `cancel`, then closes it unless the cancel was prevented. It does NOT move
 * the focus back on close (browsers do): the page must do it itself.
 * Returns the restore function and the dialogs showModal opened.
 */
export function stubDialog(): {
  restore: () => void
  opened: HTMLDialogElement[]
} {
  const proto = HTMLDialogElement.prototype as unknown as Record<
    string,
    unknown
  >
  const saved = { showModal: proto.showModal, close: proto.close }
  const opened: HTMLDialogElement[] = []
  const onEscape = (e: KeyboardEvent) => {
    if (e.key !== 'Escape') return
    const dialog = e.currentTarget as HTMLDialogElement
    const cancel = new Event('cancel', { cancelable: true })
    if (dialog.dispatchEvent(cancel)) dialog.close()
  }
  proto.showModal = function (this: HTMLDialogElement) {
    if (this.hasAttribute('open')) {
      throw new DOMException('already open', 'InvalidStateError')
    }
    this.setAttribute('open', '')
    this.dataset.testModal = 'true'
    this.addEventListener('keydown', onEscape)
    opened.push(this)
  }
  proto.close = function (this: HTMLDialogElement, value?: string) {
    if (!this.hasAttribute('open')) return
    this.removeAttribute('open')
    delete this.dataset.testModal
    this.removeEventListener('keydown', onEscape)
    if (value !== undefined) this.returnValue = value
    this.dispatchEvent(new Event('close'))
  }
  return {
    opened,
    restore() {
      proto.showModal = saved.showModal
      proto.close = saved.close
    },
  }
}

/**
 * A test whose work is long in wall clock: it drives the page's polls across
 * minutes of one-second fake-clock steps, opens the whole app many times, or
 * pays the app's first cold render of the file. On a loaded machine that is
 * far past vitest's 5 s default, and a test that times out is not cancelled:
 * it keeps running and its clean-up unmounts the tree of the tests that
 * follow it. The timeout here is at least twice the worst case measured for
 * these tests under load (comments keep no measured figures).
 */
export function heavyTest(name: string, fn: () => void | Promise<void>) {
  test(name, { timeout: 40_000 }, fn)
}

/**
 * What GET /api/node/metrics answers by default (brief 70 MT.27 `metrics=live`):
 * the cards of `node=live` by PCI address, RAM 21000 of 65536 MiB, CPU 250 per
 * mille.
 */
export const METRICS: Record<string, unknown> = {
  readAt: '2026-12-12T09:14:03Z',
  gpus: [
    { pci: '0000:03:00.0', totalMib: 32624, usedMib: 2210, reason: null },
    { pci: '0000:07:00.0', totalMib: 32624, usedMib: 30100, reason: null },
    { pci: '0000:80:00.0', totalMib: 2048, usedMib: 391, reason: null },
  ],
  ram: { totalMib: 65536, usedMib: 21000 },
  ramReason: null,
  cpu: { busyPermille: 250 },
  cpuReason: null,
}

/**
 * What GET /api/node/metrics/history answers by default (brief 70 MT.27
 * `history=ok`): five series of 720 points, a run of 30 gaps in the middle,
 * `step` 120.
 */
export const HISTORY: Record<string, unknown> = (() => {
  const start = Date.parse('2026-12-11T09:14:00Z') / 1000
  const series = (name: string, base: number) => ({
    name,
    points: Array.from({ length: 720 }, (_, i) =>
      i >= 345 && i < 375
        ? null
        : { t: start + i * 120, min: base, avg: base + 10, max: base + 20 },
    ),
  })
  return {
    range: '24h',
    step: 120,
    series: [
      series('cpu', 100),
      series('ram', 20000),
      series('vram:0000:03:00.0', 2000),
      series('vram:0000:07:00.0', 30000),
      series('vram:0000:80:00.0', 300),
    ],
  }
})()
