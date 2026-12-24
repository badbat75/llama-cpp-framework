# The stub bff for the UX check (fe/ux/check.js): serves the built web UI and
# the routes the pages read at rest, so the pages reach their shapes without a
# manager, a server.ini or a model. Loopback only.
#
# Usage: python3 stub.py <site-dir> [port]   (the site dir is fe/dist)
#
# The port defaults to 0: the OS picks a free one and the port the server got is
# printed, flushed, as the first stdout line. The caller reads the port there, so
# it never talks to a foreign server already listening on a fixed port, and a
# stub that dies at bind never goes unnoticed.
#
# The answers follow the bff's contract (fe/briefs/api-contract.md). The states
# are set with GET /__set?name=value, and read back as JSON.
import hashlib
import json
import re
import sys
import time
from http.server import SimpleHTTPRequestHandler, ThreadingHTTPServer
from urllib.parse import parse_qs, unquote, urlparse

SITE = sys.argv[1]
PORT = int(sys.argv[2]) if len(sys.argv) > 2 else 0

# The policy the bff sends with every reply (the web UI has no inline script,
# style or URL outside its own assets, so the check collects what breaks it).
CSP = (
    "default-src 'none'; script-src 'self'; style-src 'self'; font-src 'self'; "
    "img-src data:; connect-src 'self'; form-action 'none'; base-uri 'none'; "
    "frame-ancestors 'none'; require-trusted-types-for 'script'; trusted-types 'none'"
)

# session: "admin" (a signed-in `pai` member), "reader" (signed in, no
# configure), "out" (no session); inst: the instance's state; key: "withheld"
# when the bff hides OpencodeApiKey from the reader; list: "one" (today's single
# instance) or "many" (the four tiles of 08-hearth-h6-overview.md section 3);
# tags: "few" (the three of brief 12) or "long" (the widest the rule allows, the
# 8 tags of 32 characters of brief 15 section 7); load: "fast" (every read
# answers at once, every state beside the two loading ones), "slow" (the page's
# reads are held, the session answering: the page shows the skeleton of its
# first read) or "session" (only the session read is held: the boot skeleton);
# node: "ok" (the host reply of brief 18 section 0), "down" (the manager did not
# answer: `os`, `vulkan` and `gpus` are null and `nodeInfo` says
# client-unavailable) or "long" (32 GPUs of 256 unbroken characters, a host name
# of 253, the widest the node page takes).
# Brief 48, CM7b (section 3 of fe/briefs/48-downloads-and-file-delete.md, the
# Download panel's states of check.js): the jobs GET /api/downloads answers.
# `running` one job in progress, `starting` one of total 0, `failed` one with
# a long reason, `cancelled` one stopped, `finish` running at the first read
# and done (with the stub's own model profile) from the second on.
DOWNLOAD_READS = {"n": 0}

# Brief 99b (S8d8b): the llama.cpp copy the done Strata row names (its `source`),
# its profile and files, and the delete's reply, per STATE `copy`.
COPY_SOURCE = "qwen-llama"
COPY_MODEL = "/var/lib/private-ai/models/llama.cpp/qwen4-35b-a3b-UD-Q8_K_XL-00001-of-00002.gguf"
COPY_NEXT = "/var/lib/private-ai/models/llama.cpp/qwen4-35b-a3b-UD-Q8_K_XL-00002-of-00002.gguf"


def copy_profile_doc():
    usedBy = ["strata-ip"] if STATE["copy"] == "blocked" else []
    return {"id": COPY_SOURCE, "engine": "llama.cpp", "engineAvailable": True, "enabled": True,
            "values": {"model": COPY_MODEL}, "projectUrl": None, "revision": "r-copy",
            "usedBy": usedBy, "tags": []}


def copy_users():
    # Brief 113 (RA113.2): `copy=kept` one user, `copy=keptmany` two (one name holds a comma).
    if STATE["copy"] == "kept":
        return ["other-profile"]
    if STATE["copy"] == "keptmany":
        return ["other-profile", "embed, test"]
    return []


def copy_files():
    model = {"role": "model", "path": COPY_MODEL, "shards": 2, "size": 38000000000,
             "usedBy": copy_users(), "deletable": True}
    mmproj = {"role": "mmproj", "path": "/var/lib/private-ai/models/llama.cpp/mmproj-F16.gguf",
              "shards": 1, "size": 899678208, "usedBy": [], "deletable": True}
    return [model, mmproj]

# Brief 48, CM7c (section 3 of fe/briefs/48-downloads-and-file-delete.md, the
# delete's states of check.js): GET /api/profiles/model/<id>/files answers the
# linked files of any profile. `linked=` chooses: `none` (no file, the default),
# `mixed` (a model of three shards, a projector another profile links, a draft
# outside the models folder) and `unread` (503, the read fails). The query is
# `linked`, since `files=` already chooses the models folder's files.
# Brief 48, CM7d (the states `model-profile-origin` and `model-profile-origin-long`
# of check.js): `origin=` chooses the `origin` GET /api/profiles/model/<id>
# carries: `none` (null, the default), `set` (a repo of 40 characters), `long` (a
# repo of 96 characters, the 48.37 wrap at 320 px).
MODEL_ORIGIN = {
    "none": None,
    "set": {
        "repo": "ggml-org/Qwen4-35B-A3B-GGUF",
        "tag": "Q8_0",
        "commit": "a1b2c3d4e5f60718293a4b5c6d7e8f9012345678",
    },
    "long": {
        "repo": "ggml-org/" + "x" * 87,
        "tag": "Q8_0",
        "commit": "a1b2c3d4e5f60718293a4b5c6d7e8f9012345678",
    },
}

LINKED_FILES = {
    "none": [],
    "mixed": [
        {
            "role": "model",
            "path": "/var/lib/llama.cpp/models/qwen4-35b/Qwen4-35B-Q8_0-00001-of-00003.gguf",
            "shards": 3,
            "size": 52613349376,
            "usedBy": [],
            "deletable": True,
        },
        {
            "role": "mmproj",
            "path": "/var/lib/llama.cpp/models/qwen4-35b/mmproj-Qwen4.gguf",
            "shards": 1,
            "size": 899678208,
            "usedBy": ["qwen4-35b-vision", "embed, test"],
            "deletable": True,
        },
        {
            "role": "draft",
            "path": "/srv/elsewhere/draft-0.5b.gguf",
            "shards": 1,
            "size": 1932735283,
            "usedBy": [],
            "deletable": False,
        },
    ],
}

STATE = {
    "session": "admin",
    # Brief 127 (the On request states of check.js, GW10.23): `turns=none` (no
    # group, no mark; the default), `set` (two Strata and one llama.cpp instance
    # in one group, two marked, the embedder outside), `blocked` (the same, the
    # unmarked one running), `unmarked` (the page's row marked and the three
    # others, the embedder included, in its group without the mark, so the offer
    # names three), `off` (as `set` with the page's row unmarked), `unread` (the
    # marks could not be read) or `boot`
    # (as `set`, and PUT .../turns answers 409 exclusive-group-boot), or `wait`,
    # `stop`, `start` (as `set`, with a switch to 0f902a3d in that phase, the
    # page's row being the one stopped).
    # `unfitname=long` gives one of the others a 64-character label.
    "turns": "none",
    # Brief 98 (the Strata states of check.js): `engines` is one (llama.cpp alone,
    # the default), two (Strata installed too) or gone (Strata uninstalled after its
    # objects were made: GET /api/engines lists llama.cpp alone and the objects say
    # engineAvailable false); `instengine` is the engine of the instance page.
    "engines": "one",
    "instengine": "llama.cpp",
    # Brief 98c (the Strata model profile states of check.js): `strpack=empty` answers
    # the Strata model profile `strata-a` with no `pack` (the Notice of 98c.3).
    "strpack": "set",
    # Brief 98d (the Strata configuration states of check.js): `stratacfg=one` lists
    # two configurations of the profile `strata-ip`, `Qwen-fast` on and `Qwen-slow`
    # off (98d.4), and answers the entry of `a1b2c3d4` as a Strata entry.
    "stratacfg": "none",
    # Brief 109 (SG2): `stratasplit` shapes the entry of `strata-ip` with `stratacfg=one` and answers
    # the facts of `strata-a` (48 blocks, 256 experts): `two` (gpu 1,0, layer-split 26, expert-cache
    # 5000), `auto` (gpu 0,1, no layer-split, no expert-cache) or `default` (no gpu); `none` = no facts.
    "stratasplit": "none",
    # Brief 109s (SH2c): `stratashape` gives `strata-a` a shape: `q4_lite`, `hy4` or `inkling2` (the model
    # holds `native` and `tokenizer` only on the last two, and with `stratacfg=one` the entry holds
    # `gpu` and `max-context` only), or `hy4keys` (hy4 with `pack` and `spec = 4`; the entry is `one` as
    # it is, `kv = q4_0` and `vision = cpu`, so both pages hold values the shape refuses). `none` = today.
    # Brief 126: `nemochonk` (the model holds `shape`, a long `.strata` `pack`, `tokenizer` and `mmproj`)
    # and `nemokeys` (it also holds `native` and `spec = 4`, and no `tokenizer`), or `nemominfree`
    # (`nemochonk` whose entry also holds `conversation-cache-min-free-mib`).
    "stratashape": "none",
    # Brief 99 (S8d6a): `scan` chooses GET /api/strata/scan: ready (default), missing, two, failed.
    "scan": "ready",
    # Brief 116 (CL116.1, the state `model-profile-arch-unknown` of check.js): `arch` chooses the
    # architecture facts of GET /api/profiles/model/<id>/model-info: known (default: qwen3, known),
    # unknown (a 64-character name, not known to llama.cpp) or nolist (qwen3, `architectureKnown` null).
    "arch": "known",
    # Brief 112 (SA112.1, the states `instance-profile-add-none` and `instance-profile-add-unnamed`
    # of check.js): `modelpool` chooses GET /api/profiles/model: rows (default), empty (`[]`),
    # unnamed (one llama.cpp row, id 0badc0de, which /api/profiles/names does not name).
    "modelpool": "rows",
    # Brief 41 (the states `model-profile-rebased` and
    # `instance-profile-entry-rebased` of check.js): `conflict=1` answers a save
    # of the model profile or of an entry with the bff's 409 and sets `moved=1`,
    # so the page's read again finds values changed elsewhere.
    "conflict": "0",
    "moved": "0",
    # Brief 86 (86.36, the states `instance-profile-entry-copy` and
    # `instance-profile-entry-copy-gone` of check.js): `copygone=1` answers the
    # entry route of the coder profile's second entry, the one the copy's select
    # starts on, 404 as a list that lost it (86.32).
    "copygone": "0",
    # Brief 28 V2a (the state `profiles-names-failed` of check.js): `failed`
    # answers GET /api/profiles/names 503, so the names store keeps none.
    "names": "ok",
    "inst": "active",
    # Brief 90 slice 90a (the states `instance-profile-switch` and
    # `instance-profile-switch-done` of check.js): the instance profile the
    # `default` instance runs. `PUT /api/instances/<id>/profile` records the
    # profile written, and the next `GET /api/instances` answers it.
    "iprofile": "default",
    "key": "withheld",
    "list": "one",
    "tags": "few",
    # Brief 16 17a: `pool=long` adds the widest row to the server profile pool,
    # for the pool list's state. Brief 90f (the states `instance-profile-switch-one`
    # and `instance-profile-server-one` of check.js): `pool=one` answers one row
    # each from the instance profile pool and the server profile pool, the `default`
    # one, so the section's select holds the one in use alone.
    "pool": "short",
    # Brief 87 slice 87a (87.8, the state `instance-profile-placement-long` of
    # check.js): `placement=long` names the coder profile's first model with the
    # 64-character LONG_LABEL and gives it six GPUs, ctx-size 4096 and two more
    # keys, in the page's reply and in the entry route.
    "placement": "default",
    # Brief 28 V2f.7 (the states `model-profile-rename` and
    # `server-profile-rename-taken` of check.js): `long` makes the own reads of
    # the server profile `default` and of the model profile page answer the
    # 64-character name, `short` answers the id as the name.
    "pname": "short",
    "load": "fast",
    "node": "ok",
    # Brief 138 (SP138.4): the host name of GET /api/version: `short` (gpu-box)
    # or `long`, 253 characters with no break point.
    "vhost": "short",
    # Brief 70 (MT.27): GET /api/node/metrics, the node page's Usage section.
    # `live` (the default) answers the observer's cards of the node state
    # (METRICS_CARDS), `nosample` the observer with no sample yet, `nvidia`
    # cards whose driver reports no memory, `down` the observer not answering,
    # and `long` the 32 cards of node=long, each with its reading.
    "metrics": "live",
    # Brief 70 part B (MT.27): GET /api/node/metrics/history, the node page's
    # Usage history. `ok` (the default) the five series of 720 points, a run of
    # 30 gaps in the middle, `step` 120; `empty` no series; `failed` the 502;
    # `down` the observer not answering. A read naming one `series=` (the
    # metric window, brief 130) gets that series at its `range=`'s step;
    # `late` answers those reads, then 502 to the timer's (`poll=1`), and
    # `401` answers them, then 401.
    "history": "ok",
    # Brief 130 section 8: the sensors of GET /api/node/metrics. `ok` (the
    # default) each card's use and temperatures, the third card without a VRAM
    # sensor and no RAM temperature; `idle` the first card idle; `failed` every
    # reading failed; `none` no source for any; `pending` not measured yet.
    "sensors": "ok",
    # Brief 33 (the states `hf-*` of check.js; fe/briefs/33-hf-account.md,
    # section 8): the node's Hugging Face account, as GET /api/hf/account
    # answers it. `none` (the app id set, no account), `unconfigured` (no app
    # id), `ok` (a connected account whose name is 96 characters), `refresh`
    # (Hugging Face no longer renews it), `expired` and `down` (the manager did
    # not answer: 503). The device flow's modes come with E2.
    "hf": "none",
    # The Hugging Face listing of the New model profile form (brief 33 E3): `refused`
    # answers the repo as not shown (the state `hf-repo-refused` of check.js).
    "hffiles": "ok",
    # Brief 49 (CM7e, the state `model-profile-download-held` of check.js):
    # `main=repo` holds the main model's download `hf-repo` (no `model`, no
    # `mmproj`), `projector=url` the projector's `mmproj-url` alone, and
    # `draft=repo` the draft's `hf-repo-draft` alone (the two switches of the
    # held download; `draft=file` is the default).
    # Brief 51 (CM7h, the states `model-profile-other-held` and
    # `model-profile-other-removed` of check.js): `main=url` holds the main
    # model's download `model-url` alone (no `model`, no `hf-repo`).
    "main": "file",
    "projector": "rows",
    # `draftput=<key>` answers a model profile save 422 with that key, field
    # `model-draft` (`hf-repo-draft` for draft-needs-file).
    "draft": "file",
    # Brief 100 (M36b review): `draft=mtp` holds spec-type draft-mtp and no drafter
    # file; `ple=1` holds a long per-layer table path, `ple=2` two of them,
    # joined by a comma (brief 103.12).
    "ple": "0",
    # `mtp=1` makes model-info answer 4 embedded MTP heads (the radio is offered).
    "mtp": "0",
    "draftput": "none",
    # Brief 43 (section 5, the UX check's states): `draftlist=none-drafters`
    # empties the repo's drafters (46.3, brief 46); `spec=unknown` lists an
    # unknown n-gram entry in spec-type,
    # and `specput=1` answers a model profile save 422 not-one-of on spec-type.
    "draftlist": "none",
    "spec": "default",
    "specput": "0",
    "hfsearch": "ok",
    # The models folder of the Browse dialog (38 B.12a): `many` answers 300 rows,
    # so the list scrolls inside the dialog (state `model-browse-many`).
    "files": "few",
    # Brief 48, CM7b (the Download panel's states of check.js): `downloads=`
    # chooses the job GET /api/downloads lists, see DOWNLOAD_READS.
    "downloads": "none",
    # Brief 50 (CM7f, section 3: the create states of check.js): `dlpost=held`
    # holds POST /api/downloads for HOLD_S before the 202 (model-profiles-create-
    # sending), `accept` answers the 202 at once (the default). `dlread=held`
    # holds every GET /api/downloads for HOLD_S, so the panel shows the start the
    # 202 made before the first read answers (model-profiles-create-started).
    "dlpost": "accept",
    "dlread": "none",
    # Brief 99 (S8d6b): `discard=unsafe` answers a discard 422 strata-discard-unsafe.
    "discard": "ok",
    # Brief 99b (S8d8b, the offer of check.js): `copy=` chooses the llama.cpp copy
    # a done Strata row names (`downloads=copyfinish`, COPY_SOURCE): `offer` (free),
    # `blocked` (an instance profile lists it), `kept` (another profile names its
    # file), `deletedkept` (the delete answers strataKept). `none` answers no copy.
    "copy": "none",
    # Brief 48, CM7c (the states `model-profiles-delete-files` and
    # `model-profile-delete-files` of check.js): `linked=` chooses the files
    # GET /api/profiles/model/<id>/files answers, see LINKED_FILES.
    "linked": "none",
    # Brief 105 (105.14, the state `model-profile-shared-alert-105` of check.js): `sharedfile=six`
    # refuses the model profile's delete with the manager's shared-file answer, the projector and six
    # other profiles, one value each (brief 112 SA112.16: one is `c-three, d`, a comma inside a name).
    "sharedfile": "none",
    # Brief 48, CM7d (the states `model-profile-origin` and
    # `model-profile-origin-long` of check.js): `origin=` chooses the origin
    # GET /api/profiles/model/<id> carries, see MODEL_ORIGIN.
    "origin": "none",
    # The GPU distribution card's split mode (brief 14 GD1.2, brief 19 section 7):
    # `tensor` as the document carries it, `layer` with the key removed, the file's
    # mode where the block controls show.
    "split": "tensor",
    # Brief 21 (21 T.2 to 21 T.9): `ot=1` puts the state's three rules in the
    # profile, so the Tensor placement card shows its rows and their legends.
    "ot": "none",
    # Brief 22 slice IP5 (IP5.6, the state `model-profile-delete-tip` of
    # check.js): `used=1` reads the model profile listed by the `default` instance
    # profile, where its Delete is switched off. Brief 85 (85.4, the state
    # `model-profile-placement-links`): `used=2` lists it in `default` and `coder`,
    # so the page's note links both entries.
    "used": "0",
    # Brief 88 (88.30, the state `model-profile-shadows` of check.js): `shadows=two`
    # lists the two Shadows of Qwen3-27B on its model profile document; `none`
    # (the default) lists none.
    "shadows": "none",
    # Brief 96 (96.22, 96.23, the states `ip-enabled-*`, `entry-enabled` and
    # `used-by-disabled` of check.js): `disabled=one` switches off the Shadow
    # 9c0d1e2f of coder, `disabled=all` every entry of default and coder; `none`
    # (the default) keeps every entry on. `enable=refuse` answers the switch's
    # write 403, as a session that is no longer an administrator's.
    "disabled": "none",
    "enable": "ok",
    # Brief 91 (the states `instance-profile-entry-name-*` of check.js): the
    # entry's save with `display-name` answers ok (renames the Shadow, the default),
    # taken (409 profile-name-taken, field name) or invalid (422, field name).
    "ename": "ok",
    # Brief 128: `siblings=1` adds three model profiles to the list; `pickread=hold|failed` holds or
    # refuses (503) the read of a sibling's document; `same=` answers a save that sends `same-as`:
    # `ok`, `running`, `unfit` (the default instance does not fit), `gone` (422 no-model-profile-named)
    # or `twice` (422 strata-expert-profile-save-twice).
    "siblings": "0",
    "pickread": "ok",
    "same": "ok",
    # Brief 110 (the states `instance-profile-entry-rename-*` of check.js):
    # `ename=running` answers the entry save with `running: ["default"]`, and
    # `rfail=1` answers a restart POST with 502 client-service-failed.
    "rfail": "0",
    # `strataactive=1` makes the Strata instance 0f902a3d of `list=strata` active,
    # and `ename=running` then answers the entry save with it (not `default`).
    "strataactive": "0",
    # Brief 22 slice IP5 review (the state `model-profiles-narrow` of check.js):
    # `usedby=long` lists each model by the widest instance profile ids the pool
    # takes, so the check reads the Used by cell where an id has to break.
    "usedby": "short",
    # Brief 106c (106.23): `stratamodels=one` adds one Strata row (`strata-a`) to GET /api/profiles/model.
    "stratamodels": "none",
    # Brief 121 (the states `model-profiles-engines` and `model-profile-*` of check.js):
    # `twoforms=one` adds the profile `5e1a6831` (Swift-Qwen4) on both engines to GET
    # /api/profiles/model, `used` the same with a Strata instance profile using it,
    # `none` the same profile with no form (`engines: []`); `off` adds nothing.
    "twoforms": "off",
    # Brief 121 NB8b (MP121.10, the state `model-profile-sampling-refused` of check.js):
    # `dput=422` answers a save of the document route with the refusal of Temperature
    # (`part` model); `409` (MP121.18, the state `model-profile-pack-clash`) answers the
    # changed-elsewhere refusal and sets `moved=1`, the Strata pack changed there; `off`
    # answers 200.
    "dput": "off",
    # Brief 120 FU120.4: `strbuilds=two` makes the Strata server document list two installed builds;
    # `gone` (PLAN 13c) has it name `Backend = cuda` with only hip installed.
    "strbuilds": "one",
    # Brief 16 slice 17c (17c.6a, the state `instance-remove` of check.js):
    # `removable=1` says the instance's record can be removed, where the page
    # offers the remove verb.
    "removable": "0",
    # Brief 30 N1 (fe/briefs/30-not-converged.md, the states `overview-unfit`
    # and `instance-unfit` of check.js): `unfit=1` says the settings of the
    # `default` instance have not applied, for the reason of a memory refusal
    # whose model profile name is 64 characters long.
    "unfit": "0",
    # Brief 30 N3.11 (the states `server-profile-saved-unfit` and its `-many`
    # of check.js): `unfitname=long` names the one listed instance with the
    # 64-character LONG_LABEL, so the bar's notice has to break it at 320 px.
    "unfitname": "short",
    # Brief 56 RO.11 (the state `server-profile-restart-offer-clears` of
    # check.js): `restart2=1` answers the save of `default` with two running
    # instances, `default` and MANY_ID (labelled LONG_LABEL with
    # `unfitname=long`), and no row, so the bar offers two Restarts.
    "restart2": "0",
    # Brief 26, 26.3, as the IP6a review reads it (the state
    # `instance-profiles-in-use` of check.js): `instuse=race` refuses the DELETE
    # of `coder`, the profile the list says no instance runs, with the bff's 409
    # `instance-profile-in-use`: the page raced an instance taking it.
    "instuse": "free",
    # Brief 24 (24 A9, the states `list-empty` and `list-read-failed` of
    # check.js): `listread=empty` answers the instance profile list with no row,
    # `listread=failed` answers the model profile list's read with a 500,
    # `listread=down` answers the instance profile list with 503 client-unavailable
    # (brief 119, the state `instances-new-pool-down` of check.js).
    "listread": "ok",
    # Brief 24 (24 A4.1, the state `instance-address-line` of check.js):
    # `addr=ipv6` gives the instance the widest host the line takes, a
    # 39-character IPv6 address; the default is the loopback host.
    "addr": "loopback",
    # Brief 24 (24 A5.1, the state `node-gpu-memory` of check.js): `probe=node`
    # answers the probe with rows named as the node's own GPUs, so the Node
    # info page can match them; the default probe's names are the profile
    # page's.
    "probe": "default",
    # Brief 27 R5.12: `devices=pick` saves ROCm0 and Gone0, Gone0 the probe lacks (a
    # missing row); `devicesfail=503` answers the devices read 503. Brief 67 (DB.12):
    # `devices=cpu` saves the default server profile with Devices none (the CPU).
    "devices": "saved",
    "devicesfail": "ok",
    # Brief 67 (DV.9, the states `instance-profile-entry-gpu-default` of check.js):
    # `edevice=none` drops the entry's `device`, `split-mode` and `tensor-split`, so
    # no GPU is checked and the default line reads the server profile's set.
    "edevice": "keep",
    # Brief 67 SF.12 (the states `instance-failed`, `instance-failed-long` and
    # `overview-failed` of check.js): `failure=line` gives the failed `default`
    # row the engine's bind line as its reason, `long` the 300-character line
    # of SF.11 and `code` the keyed exit-code reason; `none` (the default)
    # leaves the row without a reason, as the bff answers one.
    "failure": "none",
    # Brief 47 (the states `server-profile-nccl*` of check.js): `allreduce=nccl`
    # sets the default profile's CudaAllreduce to nccl, so the Bootstrap
    # interface field shows; `default` leaves it unset.
    "allreduce": "default",
    # Brief 72 (the states `server-profile-nccl-missing` and
    # `server-profile-nccl-error` of check.js): `ifname=<value>` sets the
    # default profile's NcclSocketIfname, the Bootstrap interface field's
    # saved name; `none` (the default) leaves it unset, as the bff answers it.
    "ifname": "none",
    # Brief 36 NS3 (the states `settings-network*` of check.js): GET
    # /api/settings as `ok` (a gateway on a loopback address and the range at
    # its default), `nogateway` (not installed), `refused` (a range the
    # manager refuses: no effective value and its reason), `modelsdir` (a
    # models folder the manager refuses: the default shown, the reason
    # noted), `gwactive` (a running gateway on a non-loopback address), `gwv6long`
    # (the gateway on a long IPv6 address, brief 60), `gwunreadable`
    # (a gateway.ini the manager cannot read, brief 124), `down`
    # (503) or `failed` (500). Brief 57 WA.12: `weblocal` (the web UI at its
    # default, 127.0.0.1:23601: value null), `webpinned` (brief 64 LO.10: the
    # same address written as an explicit line, value 127.0.0.1:23601), `webv6`
    # (brief 64 LO2b: the web UI on an IPv6 address, the moved panel's command
    # then carries it). Brief
    # 125: `windows` (a Windows node, the models-dir row carrying windows:
    # true at C:\ProgramData\private-ai\models, saved from the page).
    "settings": "ok",
    # Brief 55 NS4c.12 (the states `settings-network-*` that save): PUT
    # /api/settings/{setting} as `ok` (the value stored: the next read answers
    # it), `hold` (422 engine-ports-hold-component), `unavailable` (422
    # node-listen-unavailable with the sent value), `conflict` (409
    # node-setting-changed, the stored line becoming the section's fresh value:
    # 0.0.0.0:23650 for the gateway's, /srv/models-shared for the models
    # folder's), `down` (503); `none` serves no write. Brief 65 NS6c.12, the
    # models folder's own refusals: `dirmissing` (422 node-models-dir-missing),
    # `dirnoaccess` (422 node-models-dir-no-access with the sent value and
    # private-ai), `dirbusy` (409 node-models-dir-busy), `dirlink`
    # (422 node-models-dir-link with the sent value and a long real path, brief
    # 125) and `dirnoread` (422 node-models-dir-services-no-read).
    # Every /__set carrying it forgets the stored lines.
    # Brief 57 WA.12: `moved` (a PUT of web.listen answers
    # 200 with the new url and signs the session out: every later request is
    # 401, as the dying service's), `same` (204, nothing moved; the line sent
    # is stored, brief 64 LO.10).
    "settingsput": "none",
    # Brief 66 BL5: GET /api/node/interfaces as `ok` (localhost, eno1 and a
    # long-named interface with a long public IPv6 address), `down` (503: the
    # Bind choice's failed read) or `empty` (loopback alone).
    "ifaces": "ok",
    # Brief 58 GS.12: PUT /api/gateway/enabled as `ok` (200 with the sent
    # `enabled` and a transitional state; the next GET /api/settings answers it
    # settled: active and enabled, or inactive and not), `failed` (200
    # activating, then the reads answer failed and enabled), `notinstalled`
    # (422 gateway-not-installed, then the reads answer the gateway gone) or
    # `down` (503); `none` serves no write. Every /__set carrying it forgets
    # the stored unit.
    "gatewayput": "none",
    # Brief 59 GL.11: GET /api/gateway/enabled answers the unit GET
    # /api/settings carries now; `flip` answers it at the first poll read and
    # `{installed: true, enabled: false, state: "active"}` (started by hand)
    # from the second on. Every /__set carrying it restarts the count.
    "gwlive": "none",
    # Brief 61 section 5: GET and DELETE /api/gateway/keys as `two` (two keys,
    # the second with a 64-character name of no space; a DELETE 204 removes the
    # row), `one` (the list's first key alone, the last key's delete of 68
    # NK.7), `empty` (no key), `full` (as `two`; the create, GK2b, answers 409
    # api-keys-full), `badname` (as `two`; the create answers 422
    # api-key-name-invalid on the field name) or `broken` (every route 502
    # api-key-record-invalid Sha256). A create of `two` answers 201 with a key
    # of 77 characters and the list then holds it. Every /__set carrying it
    # forgets the deletions and the creates.
    "gwkeys": "two",
    # Brief 111 section 6: GET /api/gateway/routes as `two` (the embedder and
    # Swift, both Available), `down` (Swift's instance failed, not Available),
    # `multi` (a second embedder instance, Swift not listed under its new name,
    # a second Swift name not available), `empty` (the path with no model),
    # `unreachable` (503 gateway-unreachable) or `long` (a 64-character model
    # name served by an instance labelled with 48 characters), `label27`
    # (Swift's instance labelled with 27), `many` (20 text
    # models, 60 rows), `old` (no instance says its paths, 132 LT4a) or `ended`
    # (401 session-required, brief 134).
    "gwroutes": "two",
    # Brief 132 (LT4b) section 7: `traffic=` shapes the gateway's live stream:
    # `idle` (one frame, zeros), `mix`, `wait` (with gwroutes=twostopped),
    # `last`, `lost` (503), `full` (429), `old` (422, an older gateway), or
    # `count-read`, `count-write`, `count-both` (brief 134 LT134.27).
    "traffic": "idle",
    # Brief 136 section 6: GET /api/gateway/speeds as `quiet`, `live`, `busy`,
    # `failed` (502) or `old` (422, an older gateway).
    "speeds": "quiet",
    # Brief 68 section 8.2: `gwopen=` sets the gateway's `open` word in
    # GET /api/settings and in the GET and the PUT 200 of
    # /api/gateway/enabled: `no`, `loopback` or `network` (68 NK2). `gwrow=set`
    # gives the `gateway` row the file's lines as the bff sends them, every
    # figure's `value` a string (inFlight "48", queueLength "0", queueWait "30",
    # bodySize "64", affinityTtl "7200", keepalive on with idle "120", interval
    # "15", count "5"), `gwrow=odd` the same with affinityTtl "90" (not whole
    # minutes, 75 AT.4), `gwrow=kaoff` `set` with keepalive false (77 section
    # 8), the default carrying none. `ram=` shapes the `ramMib` of
    # GET /api/node/devices: `ok` (65536, the default), `zero` (the host's "no
    # figure") or `down` (503 for that route alone, 68 GQ.13). `gqput=` shapes
    # PUT /api/settings/gateway for the limits' saves: `ok` (204), `inflight`
    # (422 gateway-in-flight-invalid), `ttl` (422 gateway-affinity-ttl-invalid,
    # 75 AT.7), `kaidle` (422 gateway-keepalive-idle-invalid, 77 KA.8), `clash`
    # (409 node-setting-changed, the read after it answering queueLength 512)
    # or `down` (503); `none` leaves the route to `settingsput=`. Every /__set
    # carrying gqput forgets the stored figures and the clash.
    "gwopen": "no",
    "gwrow": "default",
    "ram": "ok",
    "gqput": "none",
    # Brief 63 section 5: `stale=on` answers GET /api/gateway/enabled,
    # /api/instances, /api/downloads and /api/hf/account as today to the first
    # request of each after the /__set that carried it, and 503
    # client-unavailable to every later one, so a polled page keeps its last
    # good state and shows the stale-state line. Every /__set carrying it
    # restarts the counts.
    "stale": "off",
    # Brief 71 (LV7U, fe/briefs/71-log-screen.md sections 6 and 8): GET
    # /api/logs/<log>, the log screen's tail and download. `lines` (the
    # default) answers LOG_LINES, `truncated` the same lines with the flag on,
    # `empty` no lines, `404` the 404 log-unknown, `unavailable` the 503
    # log-unavailable, `failed` the 502 client-other, and `held` keeps the read
    # open for HOLD_S, for the loading state. `many` answers LOG_LINES over
    # and over, so the box scrolls.
    "logs": "lines",
    # Brief 71 part C: GET /api/logs/<log>/stream. `lines` (the default) sends
    # one `lines` event and holds the stream open, `late` the same after 2 s
    # (time to scroll up first), `gap` a `gap` event before it, `held` the
    # heartbeat alone, `429` the 429 log-streams-full, `lost` closes the
    # stream at once, every time, `lost503` closes the first one and answers
    # 503 log-unavailable to every later one, `401` the 401 session-required.
    # Every /__set carrying it restarts the count.
    "logstream": "lines",
}

# Brief 129: the stream requests since the last /__set of logstream.
LOG_STREAMS = [0]

# Brief 71 (LV7U): the lines GET /api/logs/ answers (`logs=lines` and
# `logs=truncated`), the shapes of crates/bff/src/logs.rs `tail_answer`: `{time,
# text}` rows, a time the UTC text of whole seconds or null. The table carries a
# line with no time (never a date row), two UTC dates (so the box shows its date
# rows) and a model path of no space (so a line has to break inside the box at
# 320 px).
LOG_LINES = [
    {"time": None, "text": "build: 7821 (7f4f8a2) with CUDA, Vulkan, ROCm"},
    {"time": "2026-12-11T22:41:07Z", "text": "loading model: /var/lib/llama.cpp/models/qwen4-35b-a3b-ud/Qwen4-35B-A3B-UD-Q8_K_XL-00001-of-00003.gguf"},
    {"time": "2026-12-11T22:41:09Z", "text": "load_tensors: offloaded 65/65 layers to GPU"},
    {"time": "2026-12-12T09:12:44Z", "text": "srv  listen host: 127.0.0.1 port: 9931"},
    {"time": "2026-12-12T09:12:45Z", "text": "main: server is listening on http://127.0.0.1:9931"},
    {"time": "2026-12-12T09:14:03Z", "text": "slot launch: n_ctx = 4096, n_parallel = 1"},
]

# Brief 61: the gateway's keys of `gwkeys=two`, and the ids a DELETE took out.
GW_KEYS = [
    {"id": "3f2a9c01", "name": "laptop", "created": 1765378800, "createdBy": "emiliano"},
    {"id": "0b71de44", "name": "k" * 64, "created": 1765292400, "createdBy": "anna"},
]
GW_KEYS_DELETED = set()
# Brief 61 GK.11: the key a create of `gwkeys=two` made, listed after the two.
GW_KEY_MADE = {"id": "5c0ffee1", "name": "", "created": 1765465200, "createdBy": "admin"}
GW_KEYS_ADDED = []

# Brief 111 section 6: the routes of `gwroutes=`, shaped as the committed route
# answers (fe/briefs/api-contract.md): paths, endpoints, models, instances.
GW_ENDPOINTS = ["/v1/chat/completions", "/v1/completions", "/v1/responses", "/v1/embeddings", "/v1/rerank", "/v1/models"]


# Brief 132 (LT4a): an instance also says the paths it answers and its service.
GW_TEXT_ENDPOINTS = GW_ENDPOINTS[:3]


def gw_inst(iid, engine, port, label=None, state="active", health="up", listed=True, routed=True,
            endpoints=GW_TEXT_ENDPOINTS):
    return {"id": iid, "engine": engine, "label": label, "port": port, "state": state,
            "health": health, "listed": listed, "routed": routed, "endpoints": list(endpoints),
            "service": ("strata@" if engine == "strata" else "llama.cpp@") + iid,
            "config": gw_config(iid)}


def gw_config(iid):
    """Brief 136: the configuration an instance runs, 8 hex digits."""
    return "c" + hashlib.sha256(iid.encode()).hexdigest()[:7]


# Brief 136 section 6: the four text configurations of `gwroutes=speeds`, as
# (instance, name): busy, silent, on request with recent points, with gaps.
SPEED_MODELS = [
    ("0f902a3d", "Swift-Qwen4-35B-A3B-Q8_K_XL"),
    ("5b1e09aa", "Qwen3.8-27B-Instruct-Q8_0"),
    ("7c2d11bb", "Nemotron-3-Nano-30B-Q8_0"),
    ("9a0e44cc", "gpt-oss-120b-MXFP4-GGUF"),
]


def speed_instances():
    """`list=speeds` (brief 138): the four instances of `SPEED_MODELS`, active,
    each with a label of 27 characters."""
    return [{"id": iid, "engine": "strata", "state": "active", "port": 23622 + n, "hostname": None,
             "instanceProfile": None, "tags": [], "instanceTags": [], "boot": False, "serverProfile": None,
             "label": f"Strata number {n} on this node"[:27].ljust(27, "x"), "removable": False}
            for n, (iid, _) in enumerate(SPEED_MODELS)]


def gw_speeds(mode, instance=None):
    """`speeds=` (brief 138 section 5): `quiet` (no configuration), `live`
    (one busy, one silent, one with old points, one with gaps), `busy` (every
    row has figures), `one` (the instance page: one configuration of
    `default`), `notices` (`live` with one instance not recorded and one not
    counted yet)."""
    def line(rate, places):
        return [{"t": 1000 + i * 5, "rate": rate + (i % 7), "context": None} if i in places else None
                for i in range(60)]

    def entry(iid, name, prefill, generation, places):
        return {"config": gw_config(iid), "name": name, "engine": "strata", "instances": [iid],
                "current": [iid], "use": "text", "untimed": 0, "average": None, "marks": [],
                "prefill": line(prefill, places), "generation": line(generation, places)}

    every, gaps = range(60), [*range(0, 15), *range(30, 40), 59]
    live = [(0, 780.0, 38.0, every), (1, 0.0, 0.0, []), (2, 1240.0, 44.0, range(5, 30)),
            (3, 61.0, 12.0, gaps)]
    shapes = {
        "live": live,
        # No entry for the second instance: active and in no `current`.
        "notices": [live[0], live[2], (3, 0.0, 0.0, [])],
        "busy": [(0, 1400.0, 52.0, every), (1, 300.0, 20.0, every), (2, 90.0, 9.0, every), (3, 2.0, 1.0, every)],
    }.get(mode, [])
    out = [entry(*SPEED_MODELS[n], prefill, generation, places) for n, prefill, generation, places in shapes]
    if mode == "one":
        out = [entry("default", SPEED_MODELS[0][1], 780.0, 38.0, every)]
    if instance is not None:
        out = [c for c in out if instance in c["instances"]]
    unread = [SPEED_MODELS[3][0]] if mode == "notices" else []
    return {"range": "5m", "step": 5, "start": 1000, "configurations": out, "unread": unread}


# Brief 136 section 6 (SH8b): the history's windows, `speeds=` as `hist` (three
# configurations, one not offered; charts with gaps, a mark of each kind and
# untimed answers), `hist-two` (the first with two instances), `hist-empty` (no
# configuration), `hist-down` (503), `hist-range-empty` (nothing in any range)
# `hist-ended` (401 to every range but 24 hours) or `hist-nomarks` (as `hist`
# with no change marked). `hist-sides` (brief 137) is `hist-two` with the
# averages before and after each change; `hist` sends none, as an older observer.
SPEED_RANGES = {"1h": (5, 720), "4h": (20, 720), "24h": (120, 720),
                "7d": (900, 672), "30d": (3600, 720), "1y": (86400, 366)}


def gw_speeds_list(mode):
    if mode == "hist-empty":
        return {"configurations": []}
    now = int(time.time())
    out = []
    for n, config in ((0, None), (1, None), (2, "cafecafe")):
        iid, name = SPEED_MODELS[n]
        instances = [iid, "4d5e6f70"] if n == 0 and mode in ("hist-two", "hist-sides") else [iid]
        out.append({"config": config or gw_config(iid), "name": name, "engine": "strata",
                    "instances": instances, "first": now - 2592000, "last": now - 3600 * (n + 1)})
    return {"configurations": out}


def speed_side(answers, prefill, generation):
    figure = lambda f: None if f is None else {"rate": f[0], "context": f[1]}
    return {"answers": answers, "prefill": figure(prefill), "generation": figure(generation)}


def sided_marks(start, step, places, iid):
    """Brief 137 section 6: four changes on two instances, the two of one
    moment being one event."""
    other = "4d5e6f70"
    full = speed_side(412, (790.2, 40100), (43.1, 40100))
    large = speed_side(12038, (1204, 127350), (41.7, 127350))
    one = speed_side(1, None, None)

    def mark(place, instance, kind, before, after):
        return {"t": start + place * step, "instance": instance, "kind": kind,
                "version": "0.1.92" if kind == "version" else None,
                "before": before, "after": after}

    top, both = places * 7 // 8, places * 5 // 8
    return [mark(top, iid, "version", full, speed_side(7, None, None)),
            mark(both, iid, "settings", large, full),
            mark(both, iid, "version", large, full),
            mark(places * 3 // 8, other, "settings", one, speed_side(2448, None, (92, 61020))),
            mark(places // 8, other, "settings", None, one)]


def gw_speeds_history(mode, span, config):
    step, places = SPEED_RANGES[span]
    start = (int(time.time()) // step - places + 1) * step
    answer = {"range": span, "step": step, "start": start, "configurations": []}
    if mode == "hist-range-empty":
        return answer

    def line(rate, context):
        return [None if places // 4 <= i < places // 3 else
                {"t": start + i * step, "rate": rate + (i % 11), "context": context + i * 40}
                for i in range(places)]

    iid, name = SPEED_MODELS[0]
    instances = [iid, "4d5e6f70"] if mode == "hist-sides" else [iid]
    answer["configurations"] = [{
        "config": config, "name": name, "engine": "strata", "instances": instances, "untimed": 3,
        "average": {"prefill": {"rate": 790.2, "context": 40100},
                    "generation": {"rate": 41.7, "context": 40100}},
        "prefill": line(780.0, 9000), "generation": line(38.0, 9000),
        "marks": [] if mode == "hist-nomarks" else [
                  {"t": start + places * 3 // 4 * step, "instance": iid, "kind": "version",
                   "version": "0.1.92"},
                  {"t": start + (places // 2 + 10) * step, "instance": iid, "kind": "settings",
                   "version": None},
                  {"t": start + places // 2 * step, "instance": iid, "kind": "settings",
                   "version": None}]}]
    if mode == "hist-sides":
        answer["configurations"][0]["marks"] = sided_marks(start, step, places, iid)
    return answer


def gw_routes(mode):
    swift = "Swift-Qwen4-35B-A3B-Q8_K_XL"
    embed = "Qwen3-Embedding-0.6B-Q8_0"
    models = [
        {"name": embed, "available": True, "instances": [
            gw_inst("39740683", "llama.cpp", 23621, endpoints=["/v1/embeddings"])]},
        {"name": swift, "available": True, "instances": [gw_inst("0f902a3d", "strata", 23622)]},
    ]
    if mode == "down":
        models[1] = {"name": swift, "available": False, "instances": [
            gw_inst("0f902a3d", "strata", 23622, state="failed", health="down", listed=False, routed=False)]}
    elif mode == "multi":
        models[0]["instances"].append(gw_inst(
            "5b1e09aa", "llama.cpp", 23623, label="Embedder spare", state="inactive",
            health="down", listed=False, routed=False, endpoints=["/v1/embeddings"]))
        models[1] = {"name": swift, "available": False, "instances": [
            gw_inst("0f902a3d", "strata", 23622, listed=False, routed=False)]}
        models.append({"name": swift + "-long-context-64k", "available": False, "instances": [
            gw_inst("0f902a3d", "strata", 23622, listed=False, routed=False)]})
    elif mode == "empty":
        models = []
    elif mode == "many":
        models = [{"name": "Text-Model-%02d-27B-Instruct-Q8_K_XL" % n, "available": True, "instances": [
            gw_inst("%08x" % n, "llama.cpp", 23700 + n)]} for n in range(20)]
    elif mode == "old":
        for m in models:
            for i in m["instances"]:
                i["endpoints"] = None
    elif mode == "twostopped":
        def stopped(iid, port):
            return dict(gw_inst(iid, "strata", port, state="inactive", health="unknown", routed=False),
                        startable=True, switching=None)
        models[1]["instances"] = [stopped("0f902a3d", 23622), stopped("5b1e09aa", 23624)]
    elif mode == "long":
        models = [{"name": "Swift-Qwen4-35B-A3B-Q8_K_XL-" + "x" * 36, "available": True, "instances": [
            gw_inst("0f902a3d", "strata", 23622, label="L" * 48)]}]
    elif mode == "speeds":
        models = [models[0]] + [{"name": name, "available": True, "instances": [
            gw_inst(iid, "strata", 23630 + n)]} for n, (iid, name) in enumerate(SPEED_MODELS)]
        models[3]["instances"] = [dict(gw_inst("7c2d11bb", "strata", 23632, label="NemoChonk Strata", state="inactive",
                                               health="unknown", routed=False), startable=True, switching=None)]
    elif mode == "embed":
        models = [models[0]]
    elif mode == "label27":
        models[1]["instances"][0]["label"] = "Strata Swift 35B long ctx 1"
    elif mode == "onrequest":
        models[0]["instances"][0].update(startable=False, switching=None)
        models[1]["instances"] = [dict(gw_inst("0f902a3d", "strata", 8580, label="NemoChonk Strata", state="inactive",
                                               health="unknown", routed=False), startable=True, switching=None)]
    elif mode == "blocked":
        models[0]["instances"][0].update(startable=False, switching=None)
        models[1]["instances"] = [dict(gw_inst("0f902a3d", "strata", 8580, label="NemoChonk Strata", state="inactive",
                                               health="unknown", routed=False), startable=False, switching=None)]
    elif mode in SWITCH_PHASES:
        # The target is stopped; `default` keeps answering until it stops.
        phase = SWITCH_PHASES[mode]
        stopping = [] if phase == "starting" else ["default"]
        switch = switching(phase, stopping)
        models[0]["instances"] = [dict(gw_inst("default", "llama.cpp", 9931, routed=phase == "waiting",
                                               state={"waiting": "active", "stopping": "deactivating", "starting": "inactive"}[phase]),
                                       startable=phase == "starting", switching=switch if stopping else None)]
        models[1]["instances"] = [dict(gw_inst("0f902a3d", "strata", 8580, label="NemoChonk Strata",
                                               state="activating" if phase == "starting" else "inactive",
                                               health="unknown", routed=False), startable=False, switching=switch)]
    return {"paths": [{"path": "/v1", "endpoints": GW_ENDPOINTS, "answeredByGateway": ["/v1/models"],
                       "models": models}]}


def gw_traffic(mode):
    """The one frame of the live stream (brief 132), for the models of
    gw_routes."""
    swift = ("strata", "0f902a3d", "Swift-Qwen4-35B-A3B-Q8_K_XL")
    embed = ("llama.cpp", "39740683", "Qwen3-Embedding-0.6B-Q8_0")

    def row(path, who, **counts):
        engine, iid, model = who
        out = dict.fromkeys(("queued", "receiving", "held", "reading", "working", "answering", "sent", "answered"), 0)
        out.update(counts)
        return {"path": path, "model": model, "engine": engine, "id": iid, **out}

    def speed(who, **rates):
        engine, iid, model = who
        out = dict.fromkeys(("readingRate", "answeringRate", "lastReadingRate", "lastAnsweringRate"))
        out.update(rates)
        return {"engine": engine, "id": iid, "model": model, **out}

    llama = ("llama.cpp", "39740683", "Qwen3-Embedding-0.6B-Q8_0")
    traffic, engines = [], []
    # Brief 134 LT134.27: the engine's own counts.
    if mode == "count-read":
        traffic = [row("/v1/chat/completions", swift, reading=1), row("/v1/embeddings", llama, reading=1)]
        engines = [speed(swift, readingRate=1240.0, promptRead=12400, promptTotal=43000, written=None),
                   speed(llama, promptRead=5120, promptTotal=None, written=None)]
    elif mode == "count-write":
        traffic = [row("/v1/chat/completions", swift, answering=1)]
        engines = [speed(swift, answeringRate=41.8, promptRead=None, promptTotal=None, written=1204)]
    elif mode == "count-both":
        traffic = [row("/v1/chat/completions", swift, reading=1, answering=1)]
        engines = [speed(swift, readingRate=1240.0, answeringRate=41.8, promptRead=163840,
                         promptTotal=163840, written=None)]
    elif mode == "mix":
        traffic = [row("/v1/chat/completions", swift, reading=1, answering=2),
                   row("/v1/responses", swift, working=1),
                   row("/v1/embeddings", embed, working=1, held=1)]
        engines = [speed(swift, readingRate=1240.4, answeringRate=41.7, lastAnsweringRate=44.0)]
    elif mode == "wait":
        traffic = [row("/v1/embeddings", embed, held=1),
                   row("/v1/chat/completions", (None, None, swift[2]), held=1)]
    elif mode == "last":
        engines = [speed(swift, lastReadingRate=812.4, lastAnsweringRate=44.0)]
    return {"traffic": traffic, "engines": engines}


# Brief 63: the routes `stale=on` breaks after their first read, and the reads
# of each since the last /__set of stale.
STALE_ROUTES = ("/api/gateway/enabled", "/api/gateway/routes", "/api/instances", "/api/downloads", "/api/hf/account")
STALE_READS = {}

# The poll reads of GET /api/gateway/enabled since the last /__set of gwlive.
GWLIVE_READS = [0]

# The lines a PUT /api/settings stored (brief 55), over the read's shape.
SETTINGS_STORED = {}
# The fresh value a `settingsput=conflict` write meets (55 NS4c.9, 65 NS6c.7):
# the section's line as it changed elsewhere, stored by the first 409.
CONFLICT_STORED = {
    "gateway.listen": "0.0.0.0:23650",
    "node.models-dir": "/srv/models-shared",
    "web.session-idle": "120",
}
# The gateway unit a PUT /api/gateway/enabled left (brief 58), over the read's.
GATEWAY_STORED = {}
# The gateway row's line a `gqput=clash` write meets (brief 68 section 8.2):
# queueLength as it changed elsewhere, stored by the first 409.
GATEWAY_CONFLICT_STORED = {}
# The gateway's limits a PUT /api/settings/gateway stored (brief 68 GQ.5, 75
# AT.5, 77 section 8): each figure's line as the file holds it (null: absent)
# and keepalive's line as the boolean it holds, over the read's; and the
# `gateway` row's revision, bumped by every stored save.
GATEWAY_FIGS_STORED = {}
GATEWAY_REV = ["g1"]
# The default each row of GET /api/settings carries (55 NS4c.1).
SETTINGS_DEFAULTS = {
    "web.listen": "127.0.0.1:23601",
    "gateway.listen": "127.0.0.1:23600",
    "node.engine-ports": "23620-23699",
    "node.models-dir": "/var/lib/private-ai/models",
    "web.session-idle": "30",
}


def settings_shaped(mode):
    """The GET /api/settings body of a `settings=` mode (brief 36 NS3.4)."""
    return {
        "nogateway": SETTINGS_NO_GATEWAY,
        "refused": SETTINGS_REFUSED,
        "modelsdir": SETTINGS_MODELS_DIR,
        "sessionrefused": SETTINGS_SESSION_REFUSED,
        "gwactive": SETTINGS_GATEWAY_ACTIVE,
        "gwunreadable": SETTINGS_GATEWAY_UNREADABLE,
        "gwlocal": SETTINGS_GATEWAY_LOCAL_ACTIVE,
        "gwfailed": SETTINGS_GATEWAY_FAILED,
        "gwactivating": SETTINGS_GATEWAY_ACTIVATING,
        "gwv6long": SETTINGS_GATEWAY_V6_LONG,
        "weblocal": SETTINGS_WEB_LOCAL,
        "webpinned": SETTINGS_WEB_PINNED,
        "webv6": SETTINGS_WEB_V6,
        "windows": SETTINGS_WINDOWS,
    }.get(mode, SETTINGS)


# GET /api/node/interfaces (brief 66 BL5): the BL5 fixture. eno1 has a private
# IPv4 and a unique-local IPv6 address (no public one), the 32-character name a
# long public IPv6 address.
LONG_IFACE = "Ethernet-adapter-long-name-0042"
INTERFACES = [
    {"name": "lo", "up": True, "loopback": True, "addresses": [
        {"ip": "127.0.0.1", "scope": "loopback"}, {"ip": "::1", "scope": "loopback"}]},
    {"name": "eno1", "up": True, "loopback": False, "addresses": [
        {"ip": "192.168.50.210", "scope": "private"},
        {"ip": "fd12:3456:789a:1::abcd", "scope": "private"},
        {"ip": "fe80::1c2d:3e4f:5a6b:7c8d", "scope": "link-local"}]},
    {"name": LONG_IFACE, "up": True, "loopback": False, "addresses": [
        {"ip": "2001:db8:1234:5678:9abc:def0:1234:5678", "scope": "public"}]},
]


def bind_fields(row, stored):
    """The bind fields (brief 66 P1) of a listen row: from the literal `value`
    (127.0.0.1 localhost, 0.0.0.0 all, any other the long interface), or from a
    saved {bind, port} object."""
    if isinstance(stored, dict):
        bind, port = stored["bind"], stored["port"]
        rev = "rev-" + str(abs(hash(json.dumps(stored))) % 100000)
    else:
        literal = row.get("value")
        if literal is None:
            return
        host, _, port = literal.rpartition(":")
        port = int(port)
        host = host.strip("[]")
        bind = "localhost" if host in ("127.0.0.1", "::1") else "all" if host == "0.0.0.0" else LONG_IFACE
        rev = "rev-base"
    # The bff's urls (pai_core::bind::urls): a trailing slash, no path.
    if "localhost" in bind or bind == "all" or isinstance(stored, dict):
        first = "127.0.0.1"
    else:
        first = "[%s]" % host
    row.update({"bind": bind, "port": port, "legacy": None, "revision": rev,
                "urls": ["http://%s:%d/" % (first, port)]})


def settings_read(body):
    """The read's body with each row's default and the stored lines."""
    out = json.loads(json.dumps(body))
    for key, row in out["settings"].items():
        row.setdefault("default", SETTINGS_DEFAULTS.get(key))
        stored = None
        if key in SETTINGS_STORED:
            value = SETTINGS_STORED[key]
            stored = value
            if isinstance(value, dict):
                row["value"] = None
                row["effective"] = "%s:%d" % (value["bind"], value["port"])
            else:
                row["value"] = value
                row["effective"] = value if value is not None else row["default"]
            row["reason"] = None
            for k in ("bind", "port", "legacy", "revision", "urls"):
                row.pop(k, None)
        if key in ("web.listen", "gateway.listen") and "bind" not in row:
            bind_fields(row, stored)
    # The gateway's limits row: the lines `gwrow=set` gives (brief 68 section
    # 8.2, 77 section 8), the line a `gqput=clash` stored and the lines a PUT
    # stored (brief 68 GQ.5), the row's revision bumped with them.
    figs = out["settings"].get("gateway")
    if isinstance(figs, dict):
        if STATE["gwrow"] in ("set", "odd", "kaoff"):
            # Brief 68 section 8.2, 75 section 8, 77 section 8: the file's
            # lines as the bff sends them, every figure's `value` a string
            # (KA.1) with `effective` the number; `gwrow=odd` gives the
            # stickiness a line that is not a whole number of minutes (90 s,
            # AT.4), the others as `gwrow=set`.
            for name, number in (
                ("inFlight", 48), ("queueLength", 0), ("queueWait", 30), ("bodySize", 64),
                ("affinityTtl", 90 if STATE["gwrow"] == "odd" else 7200),
            ):
                fig = figs.get(name)
                if isinstance(fig, dict):
                    fig["value"] = str(number)
                    fig["effective"] = number
            # Brief 77 section 8: `gwrow=set` gives keepalive on with its three
            # figures as the bff sends them; `gwrow=kaoff` is `set` with the
            # line false (the three fields disabled with their values, KA.5).
            on = STATE["gwrow"] != "kaoff"
            figs["keepalive"] = {"value": on, "effective": on}
            for name, line in (
                ("keepaliveIdle", "120"), ("keepaliveInterval", "15"), ("keepaliveCount", "5"),
            ):
                fig = figs.get(name)
                if isinstance(fig, dict):
                    fig["value"] = line
                    fig["effective"] = int(line)
        # Brief 133: `gwrow=switch` gives a stay line of no whole minutes, a
        # wait shorter than it and a line in the folded group.
        if STATE["gwrow"] == "switch":
            for name, number in (("switchStay", 90), ("switchWait", 60), ("switchRetryAfter", 60)):
                figs[name] = {"value": number, "effective": number}
        for name, number in GATEWAY_CONFLICT_STORED.items():
            fig = figs.get(name)
            if isinstance(fig, dict):
                fig["value"] = number
                fig["effective"] = number
        for name, number in GATEWAY_FIGS_STORED.items():
            fig = figs.get(name)
            if isinstance(fig, dict):
                fig["value"] = number
                if number is not None:
                    fig["effective"] = number
        figs["revision"] = GATEWAY_REV[0]
    if GATEWAY_STORED:
        out["gateway"] = dict(GATEWAY_STORED)
        if not GATEWAY_STORED["installed"]:
            out["settings"]["gateway.listen"] = {"value": None, "effective": None, "reason": None, "default": SETTINGS_DEFAULTS["gateway.listen"]}
    # The unit's `open` word (brief 68 NK2), shaped by `gwopen=`, last so it
    # lands on a stored unit too.
    if isinstance(out.get("gateway"), dict):
        out["gateway"]["open"] = STATE["gwopen"]
    return out

def turns_fields(rows):
    """The three fields of brief 127 on every row, as `turns=none` answers them."""
    read = STATE["turns"] != "unread"
    return [{"group": None, "startOnRequest": False if read else None, "switching": None, **row} for row in rows]


def turns_rows(first):
    """The list of `turns=set` and the modes built on it: `first` is the page's row."""
    def other(pid, engine, label, port, state, group, marked):
        return {"id": pid, "engine": engine, "state": state, "port": port, "tags": [], "instanceTags": [], "boot": False, "serverProfile": None, "label": label, "removable": False, "group": group, "startOnRequest": marked, "switching": None}

    blocked = "active" if STATE["turns"] == "blocked" else "inactive"
    marked = STATE["turns"] != "unmarked"
    rows = [
        {**first, "group": "turns-0f902a3d", "startOnRequest": STATE["turns"] != "off", "switching": None},
        other("0f902a3d", "strata", LONG_LABEL if STATE["unfitname"] == "long" else "NemoChonk Strata", 8580, "inactive", "turns-0f902a3d", marked),
        other("5b1e09aa", "strata", "Swift Strata", 8581, blocked, "turns-0f902a3d", False),
        other("39740683", "llama.cpp", "Embedder", 23621, "active", None if marked else "turns-0f902a3d", False),
    ]
    phase = SWITCH_PHASES.get(STATE["turns"])
    if phase is not None:
        stopping = [] if phase == "starting" else [first["id"]]
        for row in rows:
            if row["id"] == "0f902a3d" or row["id"] in stopping:
                row["switching"] = switching(phase, stopping)
            if phase == "starting" and row["id"] == "0f902a3d":
                row["state"] = "activating"
            # The instance that was stopped reads stopped while the target starts.
            if phase == "starting" and row["id"] == first["id"]:
                row["state"] = "inactive"
            if phase == "stopping" and row["id"] in stopping:
                row["state"] = "deactivating"
    return rows


SWITCH_PHASES = {"wait": "waiting", "stop": "stopping", "start": "starting"}


def switching(phase, stopping):
    """A switch to 0f902a3d (brief 127, section 3)."""
    return {"phase": phase, "target": "0f902a3d", "stopping": stopping}


# How long a held read stays open, for the loading states of brief 17 U17a:
# long past the 300 ms the skeleton needs, and long past the axe run, so the
# page is the same page from the marker to the last reading.
HOLD_S = 8.0

# A long unbroken name: the banner has to hold it at 320 px.
USER = "abcdefghijklmnopqrstuvwxyz012345"

# GET /api/instances with list=many (08-hearth-h6-overview.md section 3): the
# tiles' shapes. One tile per state shape, a second engine so the engine line
# shows, and an id of 40 characters with no break point, which has to break
# inside its tile. The port and the two lists of tags (brief 12) give the rows
# the tile shows: one tile with no port and no tags, and one with the highest
# port and eight tags of 32 characters, the widest facts at 320 px. The `boot`
# of brief 13 (13 N.1) is on for two tiles, off for one, and left out for one,
# the tile with no Start at boot row.
#
# The `serverProfile` of brief 20 (20 N.5, section 6) rides the same rows, for
# the nav's instance links: `default` names one, `coder` answers `null`, `embed`
# carries no key at all (the reader makes both `null`), and the 40-character id
# carries a 40-character profile with no break point, so the open nav at 320 px
# and at 200 % text has to break both inside one pill.
MANY_ID = "ABCDEFGHIJKLMNOPQRSTUVWXYZ01234567890123"
LONG_SERVER_PROFILE = "QWEN327BTHIRTYCHARACTERSPROFILE012345678"  # 40, no break point
LONG_LABEL = "QWEN327BTHIRTYCHARACTERSTILELABEL0123456789012345678901234567890"  # 64, no break point
LONG_TAG = "abcdefghijklmnopqrstuvwxyz01234"  # 31 characters
INSTANCES_MANY = [
    {"id": "default", "engine": "llama.cpp", "state": "active", "port": 8080, "tags": ["edge", "v2", "gpu"], "instanceTags": ["v2", "gpu"], "boot": True, "serverProfile": "qwen-27b", "label": "Coding assistant"},
    {"id": "coder", "engine": "llama.cpp", "state": "inactive", "port": 8580, "tags": ["coding", "fast"], "instanceTags": ["coding"], "boot": False, "serverProfile": None, "label": None},
    {"id": "embed", "engine": "llama.cpp", "state": "failed", "port": 0, "tags": [], "instanceTags": [], "label": None},
    {"id": MANY_ID, "engine": "strata", "state": "activating", "port": 65535, "tags": [LONG_TAG + str(n) for n in range(8)], "instanceTags": [LONG_TAG + str(n) for n in range(2)], "boot": True, "serverProfile": LONG_SERVER_PROFILE, "label": LONG_LABEL},
]

# The tags of the one instance the check opens (brief 15 section 7), as
# `tags=` picks them. Each tuple is the pair the list item carries: the union
# `tags` and the instance's own `instanceTags` (section 0). "few" is the shape
# of brief 12 (HEAD's fixture); "long" is the widest the rule allows
# (section 10 R3), both lists at its cap: the instance owns 8 tags of 32
# characters, and its server profile brings 8 of its own the instance does not
# carry, so the union is 16. The check then renders the 8 removable chips and
# the 8 fixed ones of `.chips-profile` (fe/ux/check.js).
LONG_OWN = [LONG_TAG + str(n) for n in range(8)]  # 32 characters, TAG_MAX
LONG_PROFILE = [LONG_TAG[:30] + "p" + str(n) for n in range(8)]  # 32 as well
OWN_TAGS = {
    "few": (["edge", "v2", "gpu"], ["v2", "gpu"]),
    "long": (LONG_OWN + LONG_PROFILE, LONG_OWN),
}

# GET /api/profiles/server (brief 15 section 6, slice C2): the pool the new-tag
# pill of the instance page reads once at each opening, for the suggestions
# under the box. One row, carrying the instance's own tags and labels it does
# not carry, so the pill has suggestions to show at 320 px and at 200 % text.
# Brief 26 slice IP6b (26.6, the state `instance-profile` of check.js): a second
# row, so an instance profile that runs one of them has another to switch to and
# the section's field is on screen.
SERVER_PROFILES = [
    {
        "id": "default",
        "engine": "llama.cpp",
        "port": 8080,
        "tags": [
            "edge",
            "v2",
            "gpu",
            "prod",
            "coding",
            "fast",
            "arm",
            "zz-top",
            "t0",
        ],
        "instance": "default",
    },
    {"id": "fast", "engine": "llama.cpp", "port": 8081, "tags": [], "instance": None},
]

# Brief 16, slice 17a: the pool list's page (`pool=long`, the state
# `server-profiles` of fe/ux/check.js). The widest row the rule allows: a
# 32-character id (ID_MAX) with the 8 tags of 32 characters the tags states
# use, run by no instance. The other states keep the pool above, so the
# new-tag pill's suggestions do not change.
# Brief 28 V2a.8: the widest row's name, 64 characters with no space, unlike
# its 32-character id.
LONG_POOL_NAME = "Ab" * 32

LONG_POOL_ROW = {
    "id": LONG_TAG + "x",  # 32 characters, the cap of an id
    "name": LONG_POOL_NAME,
    "engine": "llama.cpp",
    "port": 9931,
    "tags": LONG_OWN,
    "instance": None,
}

# The host of the instance the stub lists, by `addr` (24 A4.1).
ADDR_HOSTS = {
    "loopback": "127.0.0.1",
    "ipv6": "2001:0db8:85a3:0000:0000:8a2e:0370:7334",  # 39 characters
}


def pool_rows(rows):
    # Brief 90f (`pool=one`, the states `instance-profile-switch-one` and
    # `instance-profile-server-one` of check.js): a pool of one row, the first,
    # which is `default` in both pools; every other state sees the whole pool.
    return rows[:1] if STATE["pool"] == "one" else rows


def server_used_by(pid):
    # 26.16 (IP6f review R18): the instance profiles whose `server` names the
    # server profile, in pool order, read off INSTANCE_PROFILES below.
    return [r["id"] for r in INSTANCE_PROFILES if r["server"] == pid]


# GET /api/profiles/instance (brief 26 section 0, the states
# `instance-profiles` and `instance-profiles-new` of check.js): three profiles,
# one of them used by the `default` instance so its row's trash can is switched
# off, one with two models and one with none. Brief 26 slice IP6b (26.7, the
# states `instance-profile`, `instance-profile-add` and `instance-profile-remove`
# of check.js): `coder` carries a third model, and the writes below change this
# list in place, so a check that presses a verb sees the row move.
INSTANCE_PROFILES = [
    {"id": "default", "server": "default", "models": ["Qwen3-27B"], "usedBy": ["default"]},
    {"id": "coder", "server": "coder", "models": ["Qwen3.6-35B-A3B-UD-Q4_K_XL", "Qwen3-27B", "Swift-Flash-Next-Draft"], "usedBy": []},
    {"id": "office", "server": "default", "models": [], "usedBy": []},
]
# The bff's GET /api/profiles/instance names every row (the id when it has no name,
# crates/bff/README.md): a row with no name would put the New instance form on its
# unreadable branch (28 V2c.3).
for _row in INSTANCE_PROFILES:
    _row.setdefault("name", _row["id"])


# Brief 121 (stub `twoforms=`): one model profile on both engines (MP121.1, .2).
TWO_FORMS_ID = "5e1a6831"
TWO_FORMS_NAME = "Swift-Qwen4"


def two_forms_row():
    forms = {
        "none": [],
    }.get(STATE["twoforms"], [{"id": "llama.cpp", "available": True}, {"id": "strata", "available": strata_on() and engine_available()}])
    return {
        "id": TWO_FORMS_ID,
        "name": TWO_FORMS_NAME,
        "engine": "llama.cpp",
        "engineAvailable": True,
        "usedBy": ["strata-ip"] if STATE["twoforms"] == "used" else [],
        "model": "/m/swift/Swift-Qwen4-Q8_0.gguf",
        "engines": forms,
    }


# Brief 121 NB8b: GET /api/profiles/model/<id>/document (api-contract.md "NB7") of the
# profile on both engines: the record's neutral keys and one form per engine (`twoforms=none`
# has none, `used` a Strata Shadow).
def two_forms_document():
    none = STATE["twoforms"] == "none"
    used = STATE["twoforms"] == "used"
    # MP121.18: after the 409 of `dput=409` the document is the one saved elsewhere.
    moved = STATE["dput"] == "409" and STATE["moved"] == "1"
    return {
        "id": TWO_FORMS_ID,
        "name": TWO_FORMS_NAME,
        "values": {"temperature": "0.6", "top-k": "20", "reasoning-effort": "low"},
        "tags": [],
        "revision": "doc-r2" if moved else "doc-r1",
        "usedBy": ["strata-ip"] if used else [],
        "shadows": [
            {"profile": "strata-ip", "profileName": "strata-ip", "id": "a1b2c3d4", "name": "Qwen-fast", "enabled": True, "engine": "strata"}
        ] if used else [],
        "forms": {
            "llama.cpp": None if none else {
                "available": True,
                "values": {"model": "/m/swift/Swift-Qwen4-Q8_0.gguf", "n-predict": "2048"},
                "projectUrl": "https://huggingface.co/org/swift",
                "origin": None,
            },
            "strata": None if none else {
                "available": strata_on() and engine_available(),
                "values": {
                    "native": "/var/lib/private-ai/strata/models/swift.gguf",
                    "pack": "/var/lib/private-ai/strata/packs/swift" + ("-elsewhere" if moved else ""),
                },
            },
        },
    }


NEUTRAL_KEYS = ["temperature", "top-k", "top-p", "min-p", "presence-penalty", "repetition-penalty", "reasoning-effort"]
NEUTRAL_OF_LLAMA = {"temp": "temperature", "repeat-penalty": "repetition-penalty"}


def document_of(old):
    # A per-engine document (what GET /api/profiles/model/<id> answers) as the document
    # route answers it: the neutral keys in `values`, the rest the one form's.
    strata = old.get("engine") == "strata"
    values, form = {}, {}
    for key, value in old.get("values", {}).items():
        neutral = NEUTRAL_OF_LLAMA.get(key, key)
        if neutral in NEUTRAL_KEYS:
            values[neutral] = value
        elif key != "display-name":
            form[key] = value
    available = old.get("engineAvailable", True)
    out = {k: old[k] for k in ("id", "name", "tags", "revision", "usedBy") if k in old}
    out["values"] = values
    if "shadows" in old:
        out["shadows"] = [dict(x, engine="strata" if strata else "llama.cpp") for x in old["shadows"]]
    out["forms"] = {
        "llama.cpp": None if strata else {
            "available": available,
            "values": form,
            "projectUrl": old.get("projectUrl") or "",
            "origin": old.get("origin"),
        },
        "strata": {"available": available, "values": form} if strata else None,
    }
    return out


# Brief 128: names that differ at their end only. The llama.cpp siblings have the same layer count
# as the stub's model file and another one; the Strata one is `nemochonk` with no projector.
SIBLING_PREFIX = "Qwen3.8-35B-A3B-Flash-Next-Coder-Instruct-UD-"
SIBLINGS = {
    "a0000128": {"name": SIBLING_PREFIX + "Q8_K_XL", "engine": "llama.cpp", "blocks": None},
    "b0000128": {"name": SIBLING_PREFIX + "Q6_K_XL", "engine": "llama.cpp", "blocks": 49},
    "c0000128": {"name": SIBLING_PREFIX + "NemoChonk", "engine": "strata", "blocks": 48},
}


def sibling_rows():
    return [
        {"id": pid, "name": m["name"], "usedBy": [], "model": "/m/" + m["name"] + ".gguf", "tags": [], "engines": [{"id": m["engine"], "available": True}]}
        for pid, m in SIBLINGS.items()
    ]


def sibling_document(pid):
    m = SIBLINGS[pid]
    values = {"shape": "nemochonk", "pack": "/var/lib/private-ai/strata/packs/nemo"} if m["engine"] == "strata" else {"model": "/m/" + m["name"] + ".gguf"}
    old = {"id": pid, "name": m["name"], "tags": [], "revision": "doc-128", "usedBy": [], "shadows": [], "values": values}
    if m["engine"] == "strata":
        old["engine"] = "strata"
    return document_of(old)


# Brief 98 (the Strata states of check.js): with `engines=two` or `gone` a Strata
# server profile `strata-edge` and an instance profile `strata-ip` on it join the
# pools; `gone` answers them with engineAvailable false.
def engine_available():
    return STATE["engines"] != "gone"


def strata_on():
    return STATE["engines"] != "one"


def strata_server():
    return {
        "id": "strata-edge",
        "name": "Edge",
        "engine": "strata",
        "port": 9931,
        "tags": [],
        "engineAvailable": engine_available(),
    }


# Brief 98d (the Strata configuration states of check.js): the configurations
# `stratacfg` lists under `strata-ip` (the one-model rule of 98d.4, the entry of
# 98d.1 to 98d.3). They are Shadows of `strata-a`, on `Qwen-fast` only.
STRATA_CFGS = [
    {"id": "a1b2c3d4", "profile": "strata-ip", "model": "strata-a", "name": "Qwen-fast"},
    {"id": "b2c3d4e5", "profile": "strata-ip", "model": "strata-a", "name": "Qwen-slow"},
]


# Brief 105 (105.3, the state `instance-strata-placement-105` of check.js): `stratacfg=placement`
# lists the same two configurations with their own values: Qwen-fast places a GPU list and a
# context (`ctx 8192 · GPU 0, 1`), Qwen-slow has no key (Strata's choice).
STRATA_CFGS_PLACEMENT = [
    {"id": "a1b2c3d4", "profile": "strata-ip", "model": "strata-a", "name": "Qwen-fast", "values": {"gpu": "0,1", "max-context": "8192"}},
    {"id": "b2c3d4e5", "profile": "strata-ip", "model": "strata-a", "name": "Qwen-slow", "values": {}},
]


def strata_cfgs(pid):
    if pid != "strata-ip" or STATE["stratacfg"] == "none" or not strata_on():
        return []
    if STATE["stratacfg"] == "placement":
        return STRATA_CFGS_PLACEMENT
    return STRATA_CFGS


def strata_cfg(pid, eid):
    return next((x for x in strata_cfgs(pid) if x["id"] == eid), None)


STRATA_SPLIT_VALUES = {
    "two": {"gpu": "1,0", "layer-split": "26", "expert-cache": "5000"},
    "auto": {"gpu": "0,1"},
    "default": {"gpu": ""},
}


def strata_entry_doc(cfg):
    values = {"gpu": "0,1", "kv": "q4_0", "max-context": "8192", "vision": "cpu"}
    if STATE["stratasplit"] in STRATA_SPLIT_VALUES:
        values = dict(values, **STRATA_SPLIT_VALUES[STATE["stratasplit"]])
        if not values.get("gpu"):
            values.pop("gpu", None)
    # Brief 109s (SH2c): hy4 and inkling2 hold the two keys they take, and nothing else.
    if STATE["stratashape"] in ("hy4", "inkling2"):
        values = {"gpu": "0,1", "max-context": "8192"}
    # Brief 126 (NM4c): the nemochonk entry; `nemokeys` also holds a `kv` it refuses and `ram-gib = 8`.
    if STATE["stratashape"] in ("nemochonk", "nemokeys", "nemominfree"):
        values = {
            "gpu": "0,1",
            "max-context": "131072",
            "conversation-cache-mib": "16384",
            "conversation-cache-slots": "7",
            "vision": "gpu",
        }
        if STATE["stratashape"] == "nemokeys":
            values.update({"kv": "q8_0", "ram-gib": "8"})
        if STATE["stratashape"] == "nemominfree":
            values["conversation-cache-min-free-mib"] = "2560"
    # Brief 108c: `stratacfg=nokv` is `one` with no `kv` key (the KV cache format's Default box ticked).
    if STATE["stratacfg"] == "nokv":
        values.pop("kv", None)
    # `stratacfg=badkv` is `one` with a kv the select does not list (the extra last option, DB108c.1).
    if STATE["stratacfg"] == "badkv":
        values["kv"] = "int4"
    return {
        "profile": "strata-ip",
        "server": "strata-edge",
        "model": cfg["id"],
        "engine": "strata",
        "engineAvailable": engine_available(),
        "name": cfg["name"],
        "shadowOf": {"id": "strata-a", "name": "strata-a"},
        "enabled": cfg["id"] == "a1b2c3d4",
        "values": values,
        "revision": "r-98d-" + cfg["id"],
    }


def strata_profile():
    return {
        "id": "strata-ip",
        "name": "Edge profile",
        "server": "strata-edge",
        "engine": "strata",
        "engineAvailable": engine_available(),
        "models": ["Qwen3-27B"],
        "usedBy": [],
    }


# Brief 98b.8 (the Strata server profile state of check.js): the document of
# `strata-edge` as GET /api/profiles/server/<id> answers it: the Strata keys the
# file holds, the defaults the page names, the one installed build.
# Brief 98c (the Strata model profile state of check.js): the document of
# `strata-a` as GET /api/profiles/model/<id> answers it: the Strata keys the file
# holds (the pack and the model file named), no llama.cpp field.
def strata_model_doc():
    values = {"native": "/var/lib/private-ai/strata/models/qwen.gguf"}
    if STATE["strpack"] != "empty":
        values["pack"] = "/var/lib/private-ai/strata/packs/qwen"
    # Brief 109s (SH2c): the shape of `strata-a`.
    shape = STATE["stratashape"]
    if shape in ("q4_lite", "hy4", "inkling2"):
        values["shape"] = shape
    if shape in ("hy4", "inkling2"):
        values = {"native": values["native"], "tokenizer": "/var/lib/private-ai/strata/packs/qwen/tokenizer", "shape": shape}
    if shape == "hy4keys":
        values["shape"] = "hy4"
        values["spec"] = "4"
    if shape in ("nemochonk", "nemokeys", "nemominfree"):
        native = values["native"]
        values = {
            "shape": "nemochonk",
            "pack": "/var/lib/private-ai/strata/packs/NVIDIA-Nemotron-3-Super-120B-A12B-Base-long-name-q4_0.strata",
            "tokenizer": "/var/lib/private-ai/strata/tokenizers/nemotron",
            "mmproj": "/var/lib/private-ai/strata/packs/nemotron-vision.strata",
        }
        if shape == "nemokeys":
            del values["tokenizer"]
            values.update({"native": native, "spec": "4"})
    return {
        "id": "strata-a",
        "name": "strata-a",
        "engine": "strata",
        "engineAvailable": engine_available(),
        "values": values,
        "projectUrl": None,
        "revision": "r-strata-m1",
        "usedBy": [],
        "tags": [],
        "shadows": [],
    }


def strata_doc():
    return {
        "id": "strata-edge",
        "name": "Edge",
        "engine": "strata",
        "engineAvailable": engine_available(),
        "values": {"Parallel": "4", **({"Backend": "cuda"} if STATE["strbuilds"] == "gone" else {})},
        "defaults": {"ShutdownTimeout": "30", "AnswerRoom": "on", "ReasoningCloseRetry": "off"},
        "backends": ["hip", "cuda"] if STATE["strbuilds"] == "two" else ["hip"],
        "tags": [],
        "revision": "r-strata-1",
        "usedBy": ["strata-ip"],
        "instance": None,
    }


def instance_profiles():
    return INSTANCE_PROFILES + ([strata_profile()] if strata_on() else [])

# Brief 89.1: a list row's `shadowCount` is the number of entries the page shows
# for the profile, its models' rows plus its Shadows (the counts come from the
# profile entries above and SHADOW_PRISTINE).
def instance_profile_row(row):
    shadows = sum(1 for s in SHADOWS if s["profile"] == row["id"])
    return dict(row, shadowCount=len(profile_models(row)) + shadows)


# The placement keys of each entry of each profile (brief 26, 26.7): the page's
# read counts an entry's keys, so the Placement column says
# `instance-profile-placement-default` for 0 and `instance-profile-placement-count`
# for the rest. `coder` carries all three shapes.
PROFILE_ENTRIES = {
    "default": {"Qwen3-27B": 4},
    "coder": {
        "Qwen3.6-35B-A3B-UD-Q4_K_XL": 0,
        "Qwen3-27B": 3,
        "Swift-Flash-Next-Draft": 1,
    },
    "office": {},
    "strata-ip": {"Qwen3-27B": 2},
}

# The tags of a model profile (brief 31 A.12): the `tags` state of the stub sets
# them on the one document and on its row, `few` the two of the page's fixture,
# `long` the eight of LONG_OWN; the other model profiles carry none.
def model_tags(pid):
    if pid != "Qwen3-27B":
        return []
    return list(LONG_OWN) if STATE["tags"] == "long" else ["coding", "fast"]


# Brief 88 (88.30, the Shadow states of check.js): the Shadows the instance
# profiles serve. A Shadow is one entry of an instance profile, under its own
# 8-hex id, that serves one model profile under a name clients select. The
# pristine list is what every /__set restores (a state starts from it); the add
# and the remove of the states change SHADOWS only. `coder` holds the second
# Shadow of Qwen3-27B, Qwen3-27B_cp01, so the add form prefills Qwen3-27B_cp02.
SHADOW_PRISTINE = [
    {"id": "5e6f7a8b", "profile": "default", "model": "Qwen3-27B", "name": "Qwen3-27B"},
    {"id": "9c0d1e2f", "profile": "coder", "model": "Qwen3-27B", "name": "Qwen3-27B_cp01"},
]
SHADOWS = [dict(s) for s in SHADOW_PRISTINE]


def shadow_of(pid, sid):
    return next((s for s in SHADOWS if s["profile"] == pid and s["id"] == sid), None)


# Brief 96 (the `enabled` flag of an entry): absent in a reply means on; the
# states of `disabled` switch entries off (see STATE).
def entry_enabled(pid, eid):
    if STATE["stratacfg"] != "none" and pid == "strata-ip":
        return eid == "a1b2c3d4"
    if STATE["disabled"] == "all":
        return pid not in ("default", "coder")
    if STATE["disabled"] == "one":
        return not (pid == "coder" and eid == "9c0d1e2f")
    return True


def shadow_row(s):
    values = s["values"] if "values" in s else entry_values_of(s["profile"], s["model"])
    return {
        "id": s["id"],
        "name": s["name"],
        "enabled": entry_enabled(s["profile"], s["id"]),
        "shadowOf": {"id": s["model"], "name": s["model"]},
        "keys": len(values),
        "values": values,
    }


def model_shadows(model):
    if STATE["shadows"] != "two":
        return []
    return [
        {"profile": s["profile"], "profileName": s["profile"], "id": s["id"], "name": s["name"],
         "enabled": entry_enabled(s["profile"], s["id"])}
        for s in SHADOWS
        if s["model"] == model
    ]


# GET /api/profiles/model: rows with every engine shape the list shows. Brief 22
# slice IP5 (IP5.0): a row carries no `enabled` and no `assignments`, and carries
# `usedBy`, the instance profiles that list the model in their file order; the
# row's Delete can act when it is empty (IP5.3). Two rows are used, by one
# instance profile and by two, and two are free.
MODEL_PROFILES = [
    {"id": "Qwen3.6-35B-A3B-UD-Q4_K_XL", "engine": "llama.cpp", "engineAvailable": True, "usedBy": ["default"], "model": ""},
    {"id": "Qwen3-27B", "engine": "llama.cpp", "engineAvailable": True, "usedBy": ["default", "coder"], "model": "/m/qwen/Qwen3-27B-Q8_0.gguf"},
    {"id": "Swift-Flash-Next-Draft", "engine": "Strata", "engineAvailable": False, "usedBy": ["default", "coder"], "model": ""},
    {"id": "Old-Coder", "engine": "llama.cpp", "engineAvailable": True, "usedBy": [], "model": ""},
]

# GET /api/profiles/model with `usedby=long` (brief 22, slice IP5 review A5, the
# state `model-profiles-narrow` of check.js): the same rows listed by instance
# profile ids at the 32 character cap of an id, each carrying its break points.
# The Used by cell of these is the narrowest the id reaches, so the check reads
# where an id breaks.
USED_BY_LONG = ["office-gpu-alpha-node-0123", "private-ai-coder-profile-01"]
MODEL_PROFILES_USED_BY_LONG = [
    dict(MODEL_PROFILES[0], usedBy=[USED_BY_LONG[0]]),
    dict(MODEL_PROFILES[1], usedBy=list(USED_BY_LONG)),
    dict(MODEL_PROFILES[2], usedBy=[USED_BY_LONG[1]]),
    MODEL_PROFILES[3],
]

# GET /api/node/model-files (brief 22, slice 22C1, 22 C.10a, the state
# `model-profiles-new` of check.js): the folder the New model profile form's
# Model file picker reads. The fixture carries the 40-character path 22 C.10a
# names (the file sitting in the folder itself, `category` null), a model in a
# subfolder, and a split model listed once as its first shard (4 shards), so the
# option's text, its size and its parts line are all read at 320 px.
MODELS_DIR = "/var/lib/llama.cpp/models"
MODEL_FILES = {
    "source": "local",
    "dir": MODELS_DIR,
    "files": [
        {
            "path": f"{MODELS_DIR}/qwen3-27b.gguf",  # 40 characters (22 C.10a)
            "size": 17_400_000_000,
            "shards": 1,
            "category": None,
        },
        {
            "path": f"{MODELS_DIR}/qwen/qwen2.5-coder-7b-q5_k_m.gguf",
            "size": 5_300_000_000,
            "shards": 1,
            "category": "qwen",
        },
        {
            # 46.1 (19e-A): a drafter of the folder, the only kind the draft picker offers.
            "path": f"{MODELS_DIR}/qwen/Qwen3-27B-mtp-Q8_0.gguf",
            "size": 1_200_000_000,
            "shards": 1,
            "category": "qwen",
        },
        {
            "path": f"{MODELS_DIR}/deepseek/DeepSeek-R1-Q4_K_M.gguf",
            "size": 5_000_000_000,
            "shards": 4,
            "category": "deepseek",
        },
        {
            # 64 characters of file name (38 B.12: the Browse dialog wraps it)
            "path": f"{MODELS_DIR}/long/" + "a" * 52 + "-Q4_K_M.gguf",
            "size": 3_000_000_000,
            "shards": 1,
            "category": "long",
        },
        {
            # Brief 38 (38 F.2, 38F): the projector picker's files, one in the
            # folder itself and one with a 64-character name in a subfolder.
            "path": f"{MODELS_DIR}/mmproj-F16.gguf",
            "size": 800_000_000,
            "shards": 1,
            "category": None,
        },
        {
            "path": f"{MODELS_DIR}/vision/mmproj-" + "b" * 47 + "-F16.gguf",
            "size": 900_000_000,
            "shards": 1,
            "category": "vision",
        },
    ],
    "truncated": False,
    "error": None,
}

# GET /api/hf/files?repo=<id> (brief 22, slice 22C2, 22 C.10a, the state
# `model-profiles-new-hf` of check.js): the quants the New model profile form's
# Hugging Face half lists. 12 quants, one of them split in 3 parts (22 C.10a),
# one llama.cpp's default with a vision projector beside it, one under 0.1 GiB
# (the ` MiB` spelling) and one carrying a `hf-file`, so the radio's text, the
# size and the parts line are all read at 320 px and at 200 % text.
HF_REPO = "ggml-org/gemma-3-1b-it-GGUF"
HF_OID = "a" * 40


def hf_quant(
    tag, size, shards=1, default=False, mmproj=None, hf_file=None, drafter=None
):
    value = {"hf-repo": f"{HF_REPO}:{tag}"}
    if hf_file:
        value["hf-file"] = hf_file
    return {
        "tag": tag,
        "file": f"gemma-3-1b-it-{tag}.gguf",
        "shards": shards,
        "size": size,
        "sha256": HF_OID,
        "sidecars": {"mmproj": mmproj, "drafter": drafter},
        "value": value,
        "default": default,
    }


def hf_repo_row(repo, downloads, likes, updated, gated, params, kind, quants):
    return {
        "repo": repo,
        "downloads": downloads,
        "likes": likes,
        "updated": updated,
        "gated": gated,
        "params": params,
        "kind": kind,
        "quants": quants,
        "mmproj": False,
    }


HF_SEARCH = {
    "query": "qwen3",
    "sort": "downloads",
    "spec": None,
    "more": False,
    "repos": [
        hf_repo_row(
            "unsloth/Qwen3-8B-GGUF",
            1_234_567,
            644,
            "2026-11-20T10:00:00.000Z",
            False,
            8_200_000_000,
            "dense",
            ["Q2_K", "Q3_K_M", "Q4_K_M", "Q5_K_M", "Q6_K", "Q8_0", "F16"],
        ),
        hf_repo_row(
            "google/gemma-3-12b-it-qat-q4_0-gguf-with-a-very-long-repository-name",
            900,
            12,
            None,
            True,
            None,
            None,
            ["Q4_0"],
        ),
        # An id with no break point (38 S.12 review): the row must break it.
        hf_repo_row(
            "TheBlokeAndFriends/QwenThreeThirtyTwoBillionInstructQuantizedGGUFFilesForLlamaCpp",
            4_200,
            3,
            "2026-09-01T00:00:00.000Z",
            False,
            32_000_000_000,
            "dense",
            ["Q4_K_M"],
        ),
        hf_repo_row(
            "bartowski/Qwen3-30B-A3B-GGUF",
            55_000,
            210,
            "2026-10-02T08:30:00.000Z",
            False,
            30_500_000_000,
            "moe",
            ["IQ2_M", "Q4_K_M"],
        ),
    ],
}
HF_SEARCH_EMPTY = dict(HF_SEARCH, repos=[])


HF_FILES = {
    "source": "hf",
    "repo": HF_REPO,
    "revision": HF_OID,
    "files": [
        hf_quant("Q2_K", 52_943_360),
        hf_quant("Q3_K_S", 1_100_000_000),
        hf_quant("Q3_K_M", 1_300_000_000),
        hf_quant("Q4_K_S", 2_200_000_000),
        hf_quant(
            "Q4_K_M",
            2_400_000_000,
            default=True,
            mmproj="mmproj-F16.gguf",
            drafter={"kind": "MTP", "file": "mtp/gemma-3-1b-it-MTP-Q8_0.gguf"},
        ),
        hf_quant("Q4_K_XL", 2_600_000_000),
        hf_quant("Q5_K_S", 2_700_000_000),
        hf_quant("Q5_K_M", 2_900_000_000),
        hf_quant("Q6_K", 3_400_000_000),
        hf_quant("Q8_0", 4_100_000_000),
        hf_quant("F16", 5_300_000_000, shards=3),
        hf_quant(
            "BF16",
            5_300_000_000,
            hf_file="gemma-3-1b-it-BF16-00001-of-00002.gguf",
        ),
    ],
    # Brief 40 (40 F.3): the repo's projectors, one with a 64-character name
    # so the Repo file label wraps at 320 px, and its drafters (19c-Fb).
    "projectors": [
        {
            "file": name,
            "size": size,
            "sha256": HF_OID,
            "url": f"https://huggingface.co/{HF_REPO}/resolve/main/{name}",
        }
        for name, size in [
            ("mmproj-BF16.gguf", 851_000_000),
            ("mmproj-F16.gguf", 851_000_000),
            ("mmproj-" + "c" * 50 + "-F32.gguf", 1_700_000_000),
        ]
    ],
    "drafters": [
        {
            "file": "mtp/gemma-3-1b-it-MTP-Q8_0.gguf",
            "kind": "mtp",
            "specType": "draft-mtp",
            "shards": 1,
            "size": 120_000_000,
            "sha256": HF_OID,
        }
    ],
}

# GET /api/instances/<id>/profiles/model (brief 16, slice 17e, the state
# `instance-models` of check.js): the pool's rows with the words of the
# instance's record. The list's own switch is on (`all` inherit), so one profile
# on in the list follows it, one off in the list is served by an explicit on,
# and one on in the list is refused by an explicit off: the three shapes the
# section's rows show.
INSTANCE_MODELS = {
    "all": "inherit",
    "profiles": [
        dict(MODEL_PROFILES[1], value="inherit", viaAll=True, effective=True),
        dict(MODEL_PROFILES[3], value="on", viaAll=False, effective=True),
        dict(MODEL_PROFILES[0], value="off", viaAll=False, effective=False),
    ],
}

# GET /api/profiles/model/<id>: the one model profile page that is there. A model
# profile with no values is a real shape: every key of the model profile file is
# unset.
MODEL_PROFILE_DOC = {
    "id": "Qwen3-27B",
    "engine": "llama.cpp",
    "engineAvailable": True,
    # Brief 22 slice IP5 (IP5.0): the document carries `usedBy`, and the page
    # reads no `enabled`: the switch is gone (IP5.4), so the stub sends none and
    # every state proves the page works without it. The two states of `usedBy`
    # are the shape the Delete verb reads: the default is a profile no instance
    # profile lists, whose Save bar offers its Delete (IP5.6, 22 D4.10);
    # `used=1` (below) is the profile an instance profile lists, whose Delete is
    # switched off.
    "usedBy": [],
    "revision": "r1",
    "projectUrl": "https://huggingface.co/unsloth/Qwen3-27B-GGUF",
    "values": {
        "model": "/m/qwen/Qwen3-27B-Q8_0.gguf",
        "mmproj": "/m/qwen/mmproj-F16.gguf",
        "model-draft": "/m/qwen/Qwen3-0.6B-Q8_0.gguf",
        "spec-type": "ngram-mod,draft-mtp",
        "ctx": "4096",
        # Brief 14: a profile split over two GPUs, so the GPU distribution card
        # shows its two checked rows with their weight fields, shares and the
        # reorder buttons (GD2.1).
        "split-mode": "tensor",
        "device": "CUDA0,ROCm0",
        "tensor-split": "0.6,0.4",
    },
}

# GET /api/profiles/instance/<p>/models/<m> (brief 26, 26.10, the states
# `instance-profile-entry`, `model-profile-blocks` and `model-profile-placement`
# of check.js): one model of one instance profile, the placement keys of
# `crates/core/src/checks.rs`. The model profile's values above with the keys
# that stayed (IP5) taken out: the same shapes the two moved states read,
# `split=layer` for the block controls and `ot=1` for the Tensor placement card's
# three rules.
ENTRY_VALUES = {
    "device": "CUDA0,ROCm0",
    "split-mode": "tensor",
    "tensor-split": "0.6,0.4",
    "n-gpu-layers": "999",
    "n-cpu-moe": "8",
    "ctx-size": "4096",
    "batch-size": "2048",
    "ubatch-size": "512",
    "cache-type-k": "f16",
    "cache-type-v": "f16",
    "flash-attn": "on",
    "mmproj-device": "CUDA0",
    "mmproj-offload": "true",
    "device-draft": "CUDA0",
    "spec-draft-n-ubatch": "4",
    "spec-draft-type-k": "f16",
    "spec-draft-type-v": "f16",
    "load-on-startup": "true",
}

# The entry's keys by count (86.1): a page row and the entry route serve the
# same map, the first `count` keys of this order, so a 3-key entry shows
# ctx-size, device and one more, and a 0-key entry `{}`.
ENTRY_ORDER = ["ctx-size", "device"] + [
    k for k in ENTRY_VALUES if k not in ("ctx-size", "device")
]


def entry_values(count):
    return {k: ENTRY_VALUES[k] for k in ENTRY_ORDER[:count]}

# Brief 87 slice 87a (87.8): under `placement=long` the coder profile's first
# model is LONG_LABEL, with six GPUs, ctx-size 4096 and two more keys.
PLACEMENT_GPUS = "CUDA0,CUDA1,CUDA2,ROCm0,ROCm1,ROCm2"
# The name the names read gives LONG_LABEL under `placement=long`: long enough
# to wrap at 320 px, with break points (a name, not an id, so it can break).
PLACEMENT_LONG_NAME = "Qwen3.6 35B A3B coder placement check, a long display name"


def profile_models(row):
    models = list(row["models"])
    if STATE["placement"] == "long" and row["id"] == "coder":
        models[0] = LONG_LABEL
    return models


def entry_values_of(pid, model):
    if STATE["placement"] == "long" and pid == "coder" and model == LONG_LABEL:
        return {
            "ctx-size": "4096",
            "device": PLACEMENT_GPUS,
            "parallel": "2",
            "batch-size": "2048",
        }
    return entry_values(PROFILE_ENTRIES.get(pid, {}).get(model, 0))

# Brief 21 (fe/briefs/21-tensor-placement.md section 7): the rules of the
# `model-profile-placement` state, `ot=1`: the experts of a run of layers on the
# CPU, the embedding table on a GPU, and a hand-written pattern no kind owns, so
# the card shows three rows, their legends, and a Custom row with its Pattern.
OT_RULES = (
    r"blk\.(20|21|22|23)\.ffn_(up|down|gate|gate_up)_(ch|)exps=CPU,"
    r"^token_embd\.weight=ROCm0,"
    r"blk\.1[0-9]\..*_exps=CPU"
)

# GET /api/profiles/model/<id>/model-info (brief 19, section 7): the facts of the
# profile's model file, read: 64 blocks and a Mixture of Experts with 8 of 128
# experts used, so the GPU card is in blocks mode and the MoE pair is enabled.
# 21 T.17a (the TP3 check): the model's tensors ride along, so the placement
# state shows a coverage line under each of its three rules: 64 blocks, each
# with its three expert tensors and its attention, plus the embedding table and
# the output head. The embedding is 1.21 GiB and an expert tensor 1 MiB, so the
# one and the many texts both show, at 320 px and at 200 % text.
MODEL_TENSORS = (
    [{"name": "token_embd.weight", "bytes": 1299227607}]
    + [
        {"name": f"blk.{b}.ffn_{p}_exps.weight", "bytes": 1 << 20}
        for b in range(64)
        for p in ("up", "down", "gate")
    ]
    + [{"name": f"blk.{b}.attn_q.weight", "bytes": 1 << 20} for b in range(64)]
    + [{"name": "output.weight", "bytes": 1 << 29}]
)

MODEL_INFO = {
    "model": "/m/qwen/Qwen3-27B-Q8_0.gguf",
    "info": {
        "blockCount": 64,
        "moe": True,
        "expertCount": 128,
        "expertUsed": 8,
        "tensors": MODEL_TENSORS,
        "tensorsTruncated": False,
        "mtpHeads": 0,
    },
    "reason": None,
}

# The probe of `probe=node` (the Node info page's GPU memory section, 24 A5.1):
# two identical cards by their ids, the first one seen again by Vulkan with its
# own free figure, and the widest name the check measures at 320 px.
DEVICES_NODE = {
    "probedAt": "2026-11-20T09:14:03Z",
    "devices": [
        {"id": "ROCm0", "name": "AMD Radeon AI PRO R9700", "backend": "ROCm", "totalMib": 32624, "freeMib": 32420},
        {"id": "ROCm1", "name": "AMD Radeon AI PRO R9700", "backend": "ROCm", "totalMib": 32624, "freeMib": 30100},
        {"id": "Vulkan0", "name": "AMD Radeon AI PRO R9700 (RADV GFX1201) with a name as long as a probe can make it", "backend": "Vulkan", "totalMib": 32624, "freeMib": 31900},
    ],
}

# GET /api/node/devices (brief 14, GD): the engine's probe, in probe order, the
# CPU left out. The names are the long ones a real probe answers with: the
# widest row is the one the check measures at 320 px and at 200 % text, where a
# long id or name must wrap inside its li and ask for no sideways scroll (GD1.12).
DEVICES = {
    "probedAt": "2026-11-20T09:14:03Z",
    "devices": [
        {"id": "CUDA0", "name": "NVIDIA GeForce RTX 5080", "backend": "CUDA", "totalMib": 16304, "freeMib": 15200},
        {"id": "ROCm0", "name": "AMD Radeon AI PRO R9700 / RDNA4", "backend": "ROCm", "totalMib": 32624, "freeMib": 32420},
        {"id": "Vulkan0", "name": "Intel(R) Arc(TM) A770 Graphics", "backend": "Vulkan", "totalMib": 8129, "freeMib": 7900},
    ],
}

# GET /api/instances/default/server: the server document, as the bff gives it.
SERVER_DOC = {
    "revision": "r1",
    "values": {
        "Port": 8580, "Hostname": "localhost", "OpencodeBaseUrl": None, "OpencodeApiKey": None,
        "Threads": None, "ThreadsBatch": 8, "ModelsMax": None, "ModelsMemoryMargin": 512,
        "Webui": True, "WebuiMcpProxy": False, "LogVerbosity": 4, "SaveStateOnShutdown": False, "StateDir": None,
        "RocblasUseHipblaslt": None, "RocmHostMemoryGtt": True, "RocprofAttach": False, "CudaAllreduce": None, "NcclSocketIfname": None, "CudaDisableGraphs": False,
        "AttnRotDisable": False, "MoeCacheDirectIo": None,
    },
    "defaults": {
        "Port": 9931, "ModelsMax": 4, "ModelsMemoryMargin": 0, "OpencodeBaseUrl": "http://localhost:8580",
        "StateDir": "/var/lib/llama.cpp/state",
    },
    "limits": {
        "Port": [1, 65535], "ModelsMax": [0, 2147483647], "ModelsMemoryMargin": [0, 2147483647],
        "Threads": [1, 32], "ThreadsBatch": [1, 32],
    },
    "interfaces": [{"value": "192.168.1.20", "label": "192.168.1.20 (enp5s0)"}],
}


# The host's operating system (brief 18 section 0), the same block in both
# replies: the About page's row (18 AN.3) and the node page's top (18 AN.8).
OS = {"name": "Ubuntu", "version": "26.04", "kernel": "7.0.0-43-generic"}

# GET /api/settings (brief 36 section 2). The gateway's address is a loopback
# one, so the page shows its note once, and the range is the default, so the
# page shows (default) once.
SETTINGS = {
    "settings": {
        "web.listen": {"value": "0.0.0.0:23601", "effective": "0.0.0.0:23601", "reason": None},
        "gateway.listen": {"value": "127.0.0.1:23600", "effective": "127.0.0.1:23600", "reason": None},
        "node.engine-ports": {"value": None, "effective": "23620-23699", "reason": None},
        "node.models-dir": {"value": None, "effective": "/var/lib/private-ai/models", "reason": None},
        # Brief 133 (133.1): the session's idle limit in minutes, no line.
        "web.session-idle": {"value": None, "effective": "30", "reason": None},
        # Brief 68 GQ.2, 75 AT.2, 77 KA.2: the gateway's five limits and the
        # four keepalive members, every line absent (the defaults in use,
        # keepalive on); a PUT /api/settings/gateway stores the file's lines
        # (GATEWAY_FIGS_STORED) and the row's revision.
        "gateway": {
            "inFlight": {"effective": 32},
            "queueLength": {"effective": 256},
            "queueWait": {"effective": 30},
            "bodySize": {"effective": 32},
            "affinityTtl": {"effective": 3600},
            "keepalive": {"value": None, "effective": True},
            "keepaliveIdle": {"effective": 30},
            "keepaliveInterval": {"effective": 10},
            "keepaliveCount": {"effective": 3},
            # Brief 133 (133.12): the nine switching figures, no line.
            "switchStay": {"value": None, "effective": 120},
            "switchIdle": {"value": None, "effective": 0},
            "switchWait": {"value": None, "effective": 900},
            "switchHeld": {"value": None, "effective": 16},
            "switchCooling": {"value": None, "effective": 600},
            "switchClose": {"value": None, "effective": 5},
            "switchStop": {"value": None, "effective": 340},
            "switchStart": {"value": None, "effective": 670},
            "switchRetryAfter": {"value": None, "effective": 30},
            "revision": "g1",
            "reason": None,
        },
    },
    "gateway": {"installed": True, "enabled": False, "state": "inactive"},
    "gatewaySource": "manager",
}
SETTINGS_NO_GATEWAY = {
    **SETTINGS,
    # As the manager answers it (brief 124 GS124.7a): no `gateway` row.
    "settings": {
        **{k: v for k, v in SETTINGS["settings"].items() if k != "gateway"},
        "gateway.listen": {"value": None, "effective": None, "reason": None},
    },
    "gateway": {"installed": False, "enabled": False, "state": "inactive"},
}
SETTINGS_MODELS_DIR = {
    **SETTINGS,
    "settings": {
        **SETTINGS["settings"],
        "node.models-dir": {
            "value": "models",
            "effective": "/var/lib/private-ai/models",
            "reason": {"key": "node-models-dir-refused", "args": ["models"]},
        },
    },
}
SETTINGS_GATEWAY_ACTIVE = {
    **SETTINGS,
    "settings": {**SETTINGS["settings"], "gateway.listen": {"value": "0.0.0.0:23600", "effective": "0.0.0.0:23600", "reason": None}},
    "gateway": {"installed": True, "enabled": True, "state": "active"},
}
# Brief 133 133.7 (`settings=sessionrefused`): a line in bff.ini below the
# range, so the default is in use.
SETTINGS_SESSION_REFUSED = {
    **SETTINGS,
    "settings": {
        **SETTINGS["settings"],
        "web.session-idle": {
            "value": "5",
            "effective": "30",
            "reason": {"key": "session-idle-invalid", "args": ["5", "15", "1440"]},
        },
    },
}
# Brief 124 GS124.7b: a gateway.ini the manager cannot read: the listen row
# says why, with every field null, and there is no `gateway` row.
SETTINGS_GATEWAY_UNREADABLE = {
    **SETTINGS_GATEWAY_ACTIVE,
    "settings": {
        **{k: v for k, v in SETTINGS["settings"].items() if k != "gateway"},
        "gateway.listen": {
            "value": None, "effective": None,
            "reason": {"key": "node-file-unreadable", "args": ["gateway.ini"]},
            "bind": None, "port": None, "legacy": None, "revision": None, "urls": [],
        },
    },
}
# Brief 58: a gateway set to start at boot whose start failed (GS.6), and one
# still starting at arrival (GS.2), both on the loopback address.
SETTINGS_GATEWAY_LOCAL_ACTIVE = {**SETTINGS, "gateway": {"installed": True, "enabled": True, "state": "active"}}
SETTINGS_GATEWAY_FAILED = {**SETTINGS, "gateway": {"installed": True, "enabled": True, "state": "failed"}}
SETTINGS_GATEWAY_ACTIVATING = {**SETTINGS, "gateway": {"installed": True, "enabled": True, "state": "activating"}}
# Brief 60 CU.9: the gateway on the longest IPv6 address, so the client base
# URL is long enough to wrap at 320 px.
SETTINGS_GATEWAY_V6_LONG = {
    **SETTINGS,
    "settings": {
        **SETTINGS["settings"],
        "gateway.listen": {
            "value": "[2001:db8:1234:5678:9abc:def0:1234:5678]:23600",
            "effective": "[2001:db8:1234:5678:9abc:def0:1234:5678]:23600",
            "reason": None,
        },
    },
}
SETTINGS_WEB_LOCAL = {
    **SETTINGS,
    "settings": {**SETTINGS["settings"], "web.listen": {"value": None, "effective": "127.0.0.1:23601", "reason": None}},
}
# Brief 64 LO.10: the web UI pinned by an explicit line equal to its default,
# so ticking Default removes the line without moving the address (the bff's 204).
SETTINGS_WEB_PINNED = {
    **SETTINGS,
    "settings": {**SETTINGS["settings"], "web.listen": {"value": "127.0.0.1:23601", "effective": "127.0.0.1:23601", "reason": None}},
}
# Brief 64 LO2b: the web UI on an IPv6 address, so the moved panel's command
# holds one (its address breaks after each colon and bracket).
SETTINGS_WEB_V6 = {
    **SETTINGS,
    "settings": {
        **SETTINGS["settings"],
        "web.listen": {
            "value": "[2001:db8:1234:5678:9abc:def0:1234:5678]:23601",
            "effective": "[2001:db8:1234:5678:9abc:def0:1234:5678]:23601",
            "reason": None,
        },
    },
}
SETTINGS_REFUSED = {
    **SETTINGS,
    "settings": {
        **SETTINGS["settings"],
        "node.engine-ports": {
            "value": "23700-23620",
            "effective": None,
            "reason": {"key": "engine-ports-invalid", "args": ["23700-23620"]},
        },
    },
}
# Brief 125 (MW125): a Windows node, whose models-dir row carries windows: true:
# the folder is saved from the page like elsewhere, with its own texts.
SETTINGS_WINDOWS = {
    **SETTINGS,
    "settings": {
        **SETTINGS["settings"],
        "node.models-dir": {
            "value": None,
            "effective": "C:\\ProgramData\\private-ai\\models",
            "reason": None,
            "default": "C:\\ProgramData\\private-ai\\models",
            "windows": True,
        },
    },
}

# GET /api/version (brief 18, AN4 and AN.15): the framework's version, the
# host's name (the nav group's label and the Overview's h2) and the operating
# system. No manager: 401 or 200.
VERSION = {"version": "3.0.0", "name": "gpu-box", "os": OS}

# The three GPUs of brief 18 section 7: the AMD card with its Vulkan driver,
# the NVIDIA card with its proprietary driver, and the Intel Arc whose
# in-kernel `xe` driver sets no module version (`version` null, so its version
# is the kernel's) and which Vulkan does not see (`vulkan` null with the node
# answering "ok").
GPUS = [
    {
        "pci": "0000:03:00.0",
        "vendor": "1002",
        "name": "AMD Radeon AI PRO R9700",
        "driver": "amdgpu",
        "version": "7.1.9.31600000",
        "vulkan": {"driver": "radv", "info": "Mesa 25.2.0"},
    },
    {
        "pci": "0000:0a:00.0",
        "vendor": "10de",
        "name": "NVIDIA GeForce RTX 5090",
        "driver": "nvidia",
        "version": "580.95.05",
        "vulkan": {"driver": "NVIDIA", "info": "580.95.05"},
    },
    {
        "pci": "0000:0f:00.0",
        "vendor": "8086",
        "name": "Intel Arc B580",
        "driver": "xe",
        "version": None,
        "vulkan": None,
    },
]

# Brief 52 (52.12): node=live's rows, two R9700s by PCI address and the iGPU.
LIVE_GPUS = [
    {
        "pci": "0000:03:00.0",
        "vendor": "1002",
        "name": "AMD Radeon AI PRO R9700",
        "driver": "amdgpu",
        "version": "7.1.9.31600000",
        "vulkan": {"driver": "radv", "info": "Mesa 25.2.0"},
    },
    {
        "pci": "0000:07:00.0",
        "vendor": "1002",
        "name": "AMD Radeon AI PRO R9700",
        "driver": "amdgpu",
        "version": "7.1.9.31600000",
        "vulkan": {"driver": "radv", "info": "Mesa 25.2.0"},
    },
    {
        "pci": "0000:80:00.0",
        "vendor": "1002",
        "name": "AMD Radeon Graphics",
        "driver": "amdgpu",
        "version": "7.1.9.31600000",
        "vulkan": {"driver": "radv", "info": "Mesa 25.2.0"},
    },
]

# Brief 52 (52.12): node=mixed's rows, the R9700, the NVIDIA and the Intel;
# the card table (METRICS_CARDS) gives the first a reading and the other two
# no source.
MIXED_GPUS = [
    {
        "pci": "0000:03:00.0",
        "vendor": "1002",
        "name": "AMD Radeon AI PRO R9700",
        "driver": "amdgpu",
        "version": "7.1.9.31600000",
        "vulkan": {"driver": "radv", "info": "Mesa 25.2.0"},
    },
    {
        "pci": "0000:0a:00.0",
        "vendor": "10de",
        "name": "NVIDIA GeForce RTX 5090",
        "driver": "nvidia",
        "version": "580.95.05",
        "vulkan": {"driver": "NVIDIA", "info": "580.95.05"},
    },
    {
        "pci": "0000:0f:00.0",
        "vendor": "8086",
        "name": "Intel Arc B580",
        "driver": "xe",
        "version": None,
        "vulkan": None,
    },
]

# Brief 52 (52.12): node=readfailed's rows, the three of LIVE_GPUS; the card
# table gives each a failed read.
READFAILED_GPUS = [
    {
        "pci": "0000:03:00.0",
        "vendor": "1002",
        "name": "AMD Radeon AI PRO R9700",
        "driver": "amdgpu",
        "version": "7.1.9.31600000",
        "vulkan": {"driver": "radv", "info": "Mesa 25.2.0"},
    },
    {
        "pci": "0000:07:00.0",
        "vendor": "1002",
        "name": "AMD Radeon AI PRO R9700",
        "driver": "amdgpu",
        "version": "7.1.9.31600000",
        "vulkan": {"driver": "radv", "info": "Mesa 25.2.0"},
    },
    {
        "pci": "0000:80:00.0",
        "vendor": "1002",
        "name": "AMD Radeon Graphics",
        "driver": "amdgpu",
        "version": "7.1.9.31600000",
        "vulkan": {"driver": "radv", "info": "Mesa 25.2.0"},
    },
]


# GET /api/node (brief 13, 13 N.3, and brief 18 section 0): the host's name,
# the framework's version, the engines with their backends, the operating
# system, the Vulkan answer and the GPUs. The node page reads this one (18
# AN.8); the shell and the About page read GET /api/version (18 AN.15, AN.2).
NODE = {
    "name": "gpu-box",
    "api": "/api",
    "version": "2.99.1",
    "engines": [
        {
            "engine": "llama.cpp",
            "version": "1:1.0.0+pai2",
            "backends": [
                {"name": "cuda", "version": "13.5.0+nccl.2.32.3"},
                {"name": "rocm", "version": "10.1.0"},
                {"name": "vulkan", "version": "1.4.363.1"},
            ],
        },
    ],
    "os": OS,
    "vulkan": "ok",
    "gpus": GPUS,
}
NODE_LIVE = {**NODE, "gpus": LIVE_GPUS}
NODE_MIXED = {**NODE, "gpus": MIXED_GPUS}
NODE_READFAILED = {**NODE, "gpus": READFAILED_GPUS}

# node=down: the manager did not answer within 10 s. The reply is still 200,
# `os`, `vulkan` and `gpus` are null and `nodeInfo` says why (brief 18 section
# 0), so the node page shows its host and engines and AN.13's notice.
NODE_DOWN = {
    **NODE,
    "os": None,
    "vulkan": None,
    "gpus": None,
    "nodeInfo": {"key": "client-unavailable", "args": []},
}

# node=long: the widest the page takes, 32 GPU rows, every text of a row 256
# unbroken characters (no break point), and a host name of 253, the length
# brief 10 R1.8 measures. The ids stay real, so the rows are 32 separate
# blocks of text that has to wrap inside them.
HEX = "0123456789abcdef"
LONG_TEXT = HEX * 16  # 256 characters, none of them a space
LONG_GPUS = [
    {
        "pci": f"0000:{index:02x}:00.0",
        "vendor": HEX * 16,
        "name": LONG_TEXT,
        "driver": LONG_TEXT,
        "version": LONG_TEXT,
        "vulkan": {"driver": LONG_TEXT, "info": LONG_TEXT},
    }
    for index in range(32)
]
NODE_LONG = {**NODE, "name": LONG_TEXT[:253], "gpus": LONG_GPUS}

UNFIT_MODEL = "model-" + "a" * 58


def unfit_fields():
    if STATE["unfit"] != "1":
        return {"converged": True, "reason": None}
    return {
        "converged": False,
        "reason": {
            "key": "model-profile-over-memory",
            "args": [UNFIT_MODEL, "default", "2048", "1024"],
        },
    }


# The engine's first error line of the bind failure brief 67 A2 quotes, as the
# manager sends it (the line as data, the reason of `failure=line`).
FAILURE_LINE = "srv start: couldn't bind HTTP server socket, hostname: ::, port: 8580"
# SF.11's line: 300 characters holding a 120-character run with no break
# point (the digits), so the reason line has to break it at 320 px.
FAILURE_LONG = "0123456789" * 12 + " " + "ab " * 59 + "ab"


def failure_fields():
    mode = STATE["failure"]
    if mode == "none":
        return {"failure": None}
    if mode == "line":
        return {"failure": {"key": "instance-failed-line", "args": [FAILURE_LINE], "run": "r1"}}
    if mode == "long":
        return {"failure": {"key": "instance-failed-line", "args": [FAILURE_LONG], "run": "r1"}}
    return {"failure": {"key": "instance-failed-exit-code", "args": ["1"], "run": "r1"}}


NODE_BY_STATE = {"down": NODE_DOWN, "long": NODE_LONG, "live": NODE_LIVE, "mixed": NODE_MIXED, "readfailed": NODE_READFAILED}

# Brief 70 (MT.27): the node page's Usage section, GET /api/node/metrics. The
# observer's latest sample: `readAt` the moment of it, the cards in bus order
# (each a reading's figures or its reason), the system memory and the CPU load.
METRICS_READ_AT = "2026-12-12T09:14:03Z"

# The JSON word for Python's None, so the card table below reads as JSON.
null = None

# Brief 73 (GM73.5): the observer's cards. The readings no longer travel on the
# node rows, so this table, keyed by the `node=` state, holds them with the
# same figures as before: a card with a reading carries totalMib and usedMib,
# one without carries only its reason. The 32 cards of node=long sit at the
# rows' PCI addresses.
METRICS_CARDS = {
    "ok": [
        {"pci": "0000:03:00.0", "reason": "memory-no-source"},
        {"pci": "0000:0a:00.0", "reason": "memory-no-source"},
        {"pci": "0000:0f:00.0", "reason": "memory-no-source"},
    ],
    "live": [
        {"pci": "0000:03:00.0", "totalMib": 32624, "usedMib": 2210, "reason": null},
        {"pci": "0000:07:00.0", "totalMib": 32624, "usedMib": 30100, "reason": null},
        {"pci": "0000:80:00.0", "totalMib": 2048, "usedMib": 391, "reason": null},
    ],
    "mixed": [
        {"pci": "0000:03:00.0", "totalMib": 32624, "usedMib": 18210, "reason": null},
        {"pci": "0000:0a:00.0", "reason": "memory-no-source"},
        {"pci": "0000:0f:00.0", "reason": "memory-no-source"},
    ],
    "readfailed": [
        {"pci": "0000:03:00.0", "reason": "memory-read-failed"},
        {"pci": "0000:07:00.0", "reason": "memory-read-failed"},
        {"pci": "0000:80:00.0", "reason": "memory-read-failed"},
    ],
    "long": [
        {
            "pci": f"0000:{index:02x}:00.0",
            "totalMib": 32624,
            "usedMib": 16000,
            "reason": null,
        }
        for index in range(32)
    ],
}


# (busyPermille, tempC, vramTempC) by the card's place, a null a missing sensor.
CARD_SENSORS = [(420, 61, 70), (980, 74, 82), (50, 45, null)]


def sensor(field, value, mode, idle, family):
    """One reading's two fields, its value or the reason by `sensors=`."""
    reason_field = field.removesuffix("Permille").removesuffix("C") + "Reason"
    if mode == "failed":
        value, reason = None, f"{family}-read-failed"
    elif mode == "none" or value is None:
        value, reason = None, f"{family}-no-source"
    elif mode == "pending":
        value, reason = None, "sensor-pending"
    elif idle:
        value, reason = None, "card-idle"
    else:
        reason = None
    return {field: value, reason_field: reason}


def with_sensors(cards):
    mode = STATE["sensors"]
    out = []
    for index, card in enumerate(cards):
        busy, temp, vram = CARD_SENSORS[index % len(CARD_SENSORS)]
        idle = mode == "idle" and index == 0
        out.append(
            dict(
                card,
                **sensor("busyPermille", busy, mode, idle, "busy"),
                **sensor("tempC", temp, mode, idle, "temperature"),
                **sensor("vramTempC", vram, mode, idle, "temperature"),
            )
        )
    return out


def metrics_doc(cards, read_at=METRICS_READ_AT):
    mode = STATE["sensors"]
    cpu = sensor("cpuTempC", 58, mode, False, "temperature")
    ram = sensor("ramTempC", None, mode, False, "temperature")
    return {
        **cpu,
        **ram,
        "readAt": read_at,
        "gpus": with_sensors(cards),
        "ram": {"totalMib": 65536, "usedMib": 21000},
        "ramReason": None,
        "cpu": {"busyPermille": 250},
        "cpuReason": None,
    }

# Brief 130 (the states `metric-*`): one series of 720 points at the range's
# step, a load per mille, a memory in MiB, a temperature in degrees; this node
# has no RAM temperature, so `ram-temp` holds no series.
HISTORY_STEPS = {"1h": 5, "4h": 20, "24h": 120, "7d": 900, "30d": 3600}
HISTORY_BASES = {"cpu": 100, "ram": 20000, "gpu": 400, "vram": 16000}


def metric_history(name, span):
    step = HISTORY_STEPS[span]
    kind = name.split(":")[0]
    base = 55 if kind.endswith("-temp") else HISTORY_BASES[kind]
    points = [
        None
        if 345 <= i < 375
        else {
            "t": 1796980440 + i * step,
            "min": base,
            "avg": base + 5 + (i // 60) % 3 * 5,
            "max": base + 20,
        }
        for i in range(720)
    ]
    series = [] if kind == "ram-temp" else [{"name": name, "points": points}]
    return {"range": span, "step": step, "series": series}


def recent_history(cards):
    """The node page's tiles (brief 130): 60 buckets of 5 s for the CPU, the
    RAM and each card's use and memory, a few missing."""
    rows = [("cpu", 250, 120), ("ram", 21000, 1500)]
    for index, card in enumerate(cards):
        used = card.get("usedMib", 0)
        busy = CARD_SENSORS[index % len(CARD_SENSORS)][0]
        rows.append((f"gpu:{card['pci']}", busy, 200))
        rows.append((f"vram:{card['pci']}", used, used // 8))
    series = []
    for name, base, swing in rows:
        points = []
        for i in range(60):
            v = max(0, base - swing + swing * ((i // 7) % 3) // 2)
            points.append(
                None
                if 20 <= i < 23
                else {"t": 1796980440 + i * 5, "min": v, "avg": v, "max": v}
            )
        series.append({"name": name, "points": points})
    return {"range": "5m", "step": 5, "series": series}


# GET /api/hf/account (brief 33 section 2, api-contract.md M5c): the body of
# the state `hf=`, or None where the manager did not answer (the 503 route).
HF_LONG_NAME = "a" * 96


def hf_account():
    mode = STATE["hf"]
    body = {
        "configured": True,
        "connected": False,
        "account": None,
        "scopes": ["gated-repos"],
        "expiresAt": None,
        "state": "none",
        "flow": None,
    }
    if mode == "unconfigured":
        body["configured"] = False
    elif mode == "ok":
        body.update(connected=True, account=HF_LONG_NAME, state="ok")
    elif mode == "refresh":
        body.update(
            connected=True, account="example-user", state="refresh-failed", expiresAt=1900000000
        )
    elif mode == "pending":
        # Brief 33 E2 (section 8): a device flow of this session, the address
        # and the code long, so they must break at 320 px.
        body["flow"] = {
            "state": "pending",
            "userCode": "ABCDEFGH-IJKLMNOP-QRSTUVWX-YZ012345",
            "verificationUri": "https://huggingface.co/device-auth/" + "q" * 80,
            "expiresIn": 900,
            "key": None,
        }
    elif mode == "other":
        # Another session's flow: no code, no address (api-contract.md M5d).
        body["flow"] = {
            "state": "other",
            "userCode": None,
            "verificationUri": None,
            "expiresIn": None,
            "key": None,
        }
    elif mode == "expired":
        # M5c (crates/bff/src/hf_account.rs `view`): a record that has run out
        # is still configured and named, not connected, with its expiry.
        body.update(
            configured=True,
            connected=False,
            account="example-user",
            expiresAt=1700000000,
            state="expired",
        )
    return body


class Handler(SimpleHTTPRequestHandler):
    def __init__(self, *args, **kwargs):
        super().__init__(*args, directory=SITE, **kwargs)

    def log_message(self, *args):
        pass

    def end_headers(self):
        self.send_header("Content-Security-Policy", CSP)
        super().end_headers()

    def json(self, code, body):
        data = json.dumps(body).encode()
        self.send_response(code)
        self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(data)))
        self.end_headers()
        self.wfile.write(data)

    def log_stream(self, mode):
        """The log screen's stream (crates/bff/src/logs.rs `stream_log`), as
        `logstream=` says (STATE above). HTTP/1.0: the body ends with the
        connection."""
        if mode == "429":
            return self.json(429, {"key": "log-streams-full", "args": []})
        if mode == "401":
            return self.json(401, {"key": "session-required", "args": []})
        if mode == "lost503":
            LOG_STREAMS[0] += 1
            if LOG_STREAMS[0] > 1:
                return self.json(503, {"key": "log-unavailable", "args": []})
        self.send_response(200)
        self.send_header("Content-Type", "text/event-stream")
        self.end_headers()
        self.wfile.write(b": heartbeat\n\n")
        self.wfile.flush()
        if mode in ("lost", "lost503"):
            return
        if mode == "late":
            time.sleep(2)
        if mode == "gap":
            self.wfile.write(b"event: gap\ndata: {}\n\n")
        if mode != "held":
            data = json.dumps({"lines": LOG_LINES[-3:]})
            self.wfile.write(f"event: lines\nid: s=5679\ndata: {data}\n\n".encode())
        self.wfile.flush()
        time.sleep(HOLD_S)

    def traffic_stream(self, mode):
        """The gateway's live stream (crates/bff/src/gateway_routes.rs): one
        frame, then heartbeats until the page lets go. Its own thread
        (ThreadingHTTPServer), so no other request waits for it."""
        refused = {"lost": (503, "gateway-unreachable"), "full": (429, "gateway-traffic-full"),
                   "old": (422, "gateway-traffic-unsupported")}
        if mode in refused:
            code, key = refused[mode]
            return self.json(code, {"key": key, "args": []})
        self.send_response(200)
        self.send_header("Content-Type", "text/event-stream")
        self.end_headers()
        try:
            self.wfile.write(f"event: traffic\ndata: {json.dumps(gw_traffic(mode))}\n\n".encode())
            self.wfile.flush()
            # Longer than any state: a stream that ended would be tried again
            # and, after 3 s, take the numbers away.
            for _ in range(60):
                time.sleep(10)
                self.wfile.write(b": heartbeat\n\n")
                self.wfile.flush()
        except OSError:
            pass

    def do_GET(self):
        url = urlparse(self.path)
        p = url.path
        if p == "/__set":
            SHADOWS[:] = [dict(x) for x in SHADOW_PRISTINE]
            # Brief 99b: a state's first read of GET /api/downloads is its first, whatever
            # the state before it was (the copy states follow each other).
            DOWNLOAD_READS["n"] = 0
            for k, v in parse_qs(url.query).items():
                STATE[k] = v[0]
                if k == "settingsput":
                    SETTINGS_STORED.clear()
                    GATEWAY_FIGS_STORED.clear()
                    GATEWAY_REV[0] = "g1"
                if k == "gqput":
                    GATEWAY_FIGS_STORED.clear()
                    GATEWAY_REV[0] = "g1"
                    GATEWAY_CONFLICT_STORED.clear()
                if k == "gatewayput":
                    GATEWAY_STORED.clear()
                if k == "gwlive":
                    GWLIVE_READS[0] = 0
                if k == "gwkeys":
                    GW_KEYS_DELETED.clear()
                    GW_KEYS_ADDED.clear()
                if k == "stale":
                    STALE_READS.clear()
                if k == "logstream":
                    LOG_STREAMS[0] = 0
            return self.json(200, STATE)
        # The loading states of brief 17 U17a: `load=slow` holds every read of
        # the page, so the page is the skeleton of its first read;
        # `load=session` holds only the session one, so the page is the boot
        # skeleton. Every other state answers at once.
        if p.startswith("/api/"):
            page_read = p != "/api/session"
            held = (STATE["load"] == "slow" and page_read) or (
                STATE["load"] == "session" and not page_read
            )
            if held:
                time.sleep(HOLD_S)
        # The bff from item 13a (fe/briefs/api-contract.md): with no session,
        # every route beside the session one answers 401 session-required, so
        # the signed-out pages can only be the sign-in page.
        if p.startswith("/api/") and p != "/api/session" and STATE["session"] == "out":
            return self.json(401, {"key": "session-required", "args": []})
        if p == "/api/version":
            if STATE["vhost"] == "long":
                return self.json(200, {**VERSION, "name": "h" * 253})
            return self.json(200, VERSION)
        # Brief 63 section 5: the polled routes answer once, then 503.
        if STATE["stale"] == "on" and p in STALE_ROUTES:
            STALE_READS[p] = STALE_READS.get(p, 0) + 1
            if STALE_READS[p] > 1:
                return self.json(503, {"key": "client-unavailable", "args": []})
        # Brief 59 GL.11: the Gateway page's poll, the unit the settings read
        # carries now, shaped by `gwlive=`.
        if p == "/api/gateway/enabled":
            GWLIVE_READS[0] += 1
            if STATE["gwlive"] == "flip" and GWLIVE_READS[0] > 1:
                return self.json(200, {"installed": True, "enabled": False, "state": "active"})
            if STATE["settings"] == "down":
                return self.json(503, {"key": "client-unavailable", "args": []})
            if STATE["settings"] == "failed":
                return self.json(500, {"key": "client-other", "args": []})
            return self.json(200, settings_read(settings_shaped(STATE["settings"]))["gateway"])
        # Brief 61: the keys card's list, shaped by `gwkeys=`.
        if p == "/api/gateway/keys":
            if STATE["gwkeys"] == "broken":
                return self.json(502, {"key": "api-key-record-invalid", "args": ["Sha256"]})
            if STATE["gwkeys"] == "empty":
                return self.json(200, {"keys": []})
            base = GW_KEYS[:1] if STATE["gwkeys"] == "one" else GW_KEYS
            listed = base + GW_KEYS_ADDED
            return self.json(200, {"keys": [k for k in listed if k["id"] not in GW_KEYS_DELETED]})
        # Brief 132 (LT4b): the live stream, shaped by `traffic=`.
        if p == "/api/gateway/traffic":
            return self.traffic_stream(STATE["traffic"])
        # Brief 136: the live speeds, shaped by `speeds=`.
        if p == "/api/gateway/speeds/configurations":
            if STATE["speeds"] == "hist-down":
                return self.json(503, {"key": "metrics-unavailable", "args": []})
            return self.json(200, gw_speeds_list(STATE["speeds"]))
        if p == "/api/gateway/speeds":
            query = dict(pair.split("=", 1) for pair in
                         self.path.partition("?")[2].split("&") if "=" in pair)
            if query.get("range", "5m") != "5m":
                if STATE["speeds"] == "hist-down":
                    return self.json(503, {"key": "metrics-unavailable", "args": []})
                if STATE["speeds"] == "hist-ended" and query["range"] != "24h":
                    return self.json(401, {"key": "session-required", "args": []})
                return self.json(200, gw_speeds_history(
                    STATE["speeds"], query["range"], query.get("config")))
            if STATE["speeds"] == "failed":
                return self.json(502, {"key": "client-other", "args": []})
            if STATE["speeds"] == "down":
                return self.json(503, {"key": "metrics-unavailable", "args": []})
            return self.json(200, gw_speeds(STATE["speeds"], query.get("instance")))
        # Brief 111: the Models offered section's read, shaped by `gwroutes=`.
        if p == "/api/gateway/routes":
            # Brief 134 LT134.15: the session gone under an open window.
            if STATE["gwroutes"] == "ended":
                return self.json(401, {"key": "session-required", "args": []})
            if STATE["gwroutes"] == "unreachable":
                return self.json(503, {"key": "gateway-unreachable", "args": []})
            return self.json(200, gw_routes(STATE["gwroutes"]))
        # The Network page's one read (brief 36 NS3.4), shaped by `settings=`.
        if p == "/api/settings":
            mode = STATE["settings"]
            if mode == "down":
                return self.json(503, {"key": "client-unavailable", "args": []})
            if mode == "failed":
                return self.json(500, {"key": "client-other", "args": []})
            return self.json(200, settings_read(settings_shaped(mode)))
        # Brief 66 BL5: the machine's interfaces, shaped by `ifaces=`.
        if p == "/api/node/interfaces":
            mode = STATE["ifaces"]
            if mode == "down":
                return self.json(503, {"key": "client-unavailable", "args": []})
            if mode == "empty":
                return self.json(200, INTERFACES[:1])
            return self.json(200, INTERFACES)
        # The host and its GPUs (brief 13 and brief 18): only the node page
        # reads this one (18 AN.15), and `node=` sets its shape.
        if p == "/api/node":
            return self.json(200, NODE_BY_STATE.get(STATE["node"], NODE))
        # The host's GPUs, for the model profile page's GPU distribution card
        # (brief 14): the probe the manager caches, with the moment it ran.
        if p == "/api/node/devices":
            if STATE["devicesfail"] == "503":
                return self.json(503, {"key": "client-unavailable", "args": []})
            # Brief 68 GQ.13, section 8.2: the host's RAM travels with the
            # probe; `ram=zero` the host's "no figure" and `ram=down` the
            # failed read, each leaving the Gateway page its plain memory
            # line.
            if STATE["ram"] == "down":
                return self.json(503, {"key": "client-unavailable", "args": []})
            body = dict(DEVICES_NODE if STATE["probe"] == "node" else DEVICES)
            body["ramMib"] = 0 if STATE["ram"] == "zero" else 65536
            return self.json(200, body)
        # Brief 70 (MT.27): the node page's Usage section reads the live
        # figures from here, `metrics=` shaping the answer (STATE above).
        if p == "/api/node/metrics":
            mode = STATE["metrics"]
            if mode == "down":
                return self.json(503, {"key": "metrics-unavailable", "args": []})
            if mode == "nosample":
                return self.json(200, metrics_doc([], read_at=None))
            if mode == "nvidia":
                return self.json(
                    200,
                    metrics_doc(
                        [
                            {"pci": row["pci"], "reason": "memory-no-source"}
                            for row in MIXED_GPUS
                        ]
                    ),
                )
            if mode == "long":
                return self.json(200, metrics_doc(METRICS_CARDS["long"]))
            # Brief 73 (GM73.5): the cards of the node state's table; node=down
            # has none, its /api/node answer carrying no GPUs.
            node = STATE["node"]
            cards = [] if node == "down" else METRICS_CARDS.get(node, METRICS_CARDS["ok"])
            return self.json(200, metrics_doc(cards))
        # Brief 70 part B (MT.27): the Usage history read, shaped by `history=`
        # (STATE above). The 200 shape is the bff's (crates/bff/src/metrics.rs
        # `history_answer`): {range, step, series}, each point {t, min, avg,
        # max} with t a Unix second and the figures as the observer wrote them
        # (ARCHITECTURE.md M5 "The wire"), a bucket with no sample a null point.
        if p == "/api/node/metrics/history":
            mode = STATE["history"]
            query = {k: v[0] for k, v in parse_qs(url.query).items()}
            if "poll" in query and mode == "late":
                return self.json(502, {"key": "client-other", "args": []})
            if "poll" in query and mode == "401":
                return self.json(401, {"key": "session-required", "args": []})
            if mode == "failed":
                return self.json(502, {"key": "client-other", "args": []})
            if mode == "down":
                return self.json(503, {"key": "metrics-unavailable", "args": []})
            if mode == "empty":
                return self.json(200, {"range": "24h", "step": 120, "series": []})
            if query.get("range") == "5m" and "series" not in query:
                cards = METRICS_CARDS.get(STATE["node"], METRICS_CARDS["ok"])
                return self.json(200, recent_history(cards))
            if "series" in query:
                return self.json(200, metric_history(query["series"], query["range"]))
            # mode "ok" (the default): the five series of node=live's cards
            # (cpu, ram and a vram series per card), 720 points at step 120
            # over the 24 h up to the live sample, a run of 30 gaps (the
            # points 345 to 374) in the middle.
            start = 1796980440  # 2026-12-11T09:14:00Z, the first bucket
            rows = [("cpu", 100), ("ram", 20000)] + [
                (f"vram:{card['pci']}", card["usedMib"])
                for card in METRICS_CARDS["live"]
            ]
            series = [
                {
                    "name": name,
                    "points": [
                        None
                        if 345 <= i < 375
                        else {
                            "t": start + i * 120,
                            "min": base,
                            "avg": base + 10,
                            "max": base + 20,
                        }
                        for i in range(720)
                    ],
                }
                for name, base in rows
            ]
            return self.json(200, {"range": "24h", "step": 120, "series": series})
        if p == "/api/hf/account":
            if STATE["hf"] == "down":
                return self.json(503, {"key": "client-unavailable", "args": []})
            return self.json(200, hf_account())
        if p == "/api/session":
            if STATE["session"] == "out":
                return self.json(401, {"key": "session-required", "args": []})
            return self.json(200, {"user": USER, "canConfigure": STATE["session"] == "admin"})
        if p == "/api/instances":
            # Brief 102 section 7.3: `list=strata` is `default` (llama.cpp, active) beside
            # the Strata row 0f902a3d at :8580, inactive and removable.
            if STATE["list"] == "strata":
                return self.json(200, turns_fields([
                    {"id": "default", "engine": "llama.cpp", "state": "active", "port": 9931, "hostname": ADDR_HOSTS[STATE["addr"]], "instanceProfile": STATE["iprofile"], "tags": [], "instanceTags": [], "boot": True, "serverProfile": "qwen-27b", "label": None, "removable": False},
                    {"id": "0f902a3d", "engine": "strata", "state": "active" if STATE["strataactive"] == "1" else "inactive", "port": 8580, "hostname": ADDR_HOSTS[STATE["addr"]], "instanceProfile": STATE["iprofile"], "tags": [], "instanceTags": [], "boot": False, "serverProfile": None, "label": None, "removable": True},
                ]))
            if STATE["list"] == "many":
                return self.json(200, turns_fields(INSTANCES_MANY))
            if STATE["list"] == "speeds":
                return self.json(200, turns_fields(speed_instances()))
            # The one instance of the page the check opens: its port, its tags
            # (brief 15, `tags=`) where the profile brings one the instance does
            # not carry (12), its boot (13 N.1), on, as its /boot read says, and
            # its server profile (brief 20 section 6). 16 17f.12: no label, so
            # the name the page's heading, the nav's link and the tile show is
            # `instance-name-auto` with the engine and the port, "llama.cpp :9931",
            # and the nav says nothing beside it (17f.2). 16 17c.6a: `removable=1`
            # says the record can be removed, where the page offers the verb.
            tags, profile = OWN_TAGS[STATE["tags"]]
            # Brief 26 IP6f (26.13, 26.14): the record carries its instance
            # profile and its address, which the page's two new sections read.
            # Brief 67 SF.12: `failure=` gives the row its reason (BLs4's pair).
            row = {"id": "default", "engine": STATE["instengine"], "state": STATE["inst"], "port": 9931, "hostname": ADDR_HOSTS[STATE["addr"]], "instanceProfile": STATE["iprofile"], "tags": tags, "instanceTags": profile, "boot": True, "serverProfile": "qwen-27b", "label": LONG_LABEL if STATE["unfitname"] == "long" else None, "removable": STATE["removable"] == "1", **unfit_fields(), **failure_fields()}
            if STATE["turns"] in ("set", "blocked", "boot", "unmarked", "off", *SWITCH_PHASES):
                return self.json(200, turns_rows(row))
            return self.json(200, turns_fields([row]))
        # The boot row of the tiles and the instance page's boot field
        # (08-hearth-h6-overview.md section 3): on for default, off for every
        # other instance.
        parts = p.split("/")
        if len(parts) == 5 and parts[1:3] == ["api", "instances"] and parts[4] == "boot":
            return self.json(200, {"enabled": unquote(parts[3]) == "default"})
        # The instance page of the check is the instance "default".
        if p == "/api/instances/default/server":
            doc = dict(SERVER_DOC)
            if STATE["key"] == "withheld":
                doc["withheld"] = ["OpencodeApiKey"]
            return self.json(200, doc)
        # Brief 16 slice 17e (the state `instance-models` of check.js): the model
        # profiles the instance serves, with the words of its record.
        if p == "/api/instances/default/profiles/model":
            return self.json(200, INSTANCE_MODELS)
        # Brief 98.B1 (GET /api/engines): llama.cpp, and Strata once it is installed
        # (`engines=two`); `gone` lists llama.cpp alone.
        if p == "/api/engines":
            engines = [
                {"id": "llama.cpp", "name": "llama.cpp", "version": "2.99.0", "backends": [{"name": "vulkan", "version": "1.4"}]}
            ]
            if STATE["engines"] == "two":
                engines.append({"id": "strata", "name": "Strata", "version": "0.9.0", "backends": [{"name": "hip", "version": "6.4"}]})
            return self.json(200, engines)
        if p == "/api/profiles/server":
            # Brief 16 17a: the pool list's page (`pool=long`) gains the widest
            # row the rule allows; every other state sees today's pool, so the
            # new-tag pill's suggestions are unchanged.
            rows = SERVER_PROFILES + ([strata_server()] if strata_on() else []) + (
                [LONG_POOL_ROW] if STATE["pool"] == "long" else []
            )
            rows = pool_rows(rows)
            return self.json(
                200,
                [
                    dict(
                        r,
                        usedBy=server_used_by(r["id"]),
                        name=None
                        if STATE["names"] == "failed"
                        else r.get("name", r["id"]),
                    )
                    for r in rows
                ],
            )
        # Brief 28 V1e (the names store of V2a, the state `profiles-names-failed`
        # of check.js): the three pools' names in one answer, or 503 when the
        # state says so. A row names itself by its id unless it says otherwise.
        if p == "/api/profiles/names":
            if STATE["names"] == "failed":
                return self.json(503, {"key": "client-unavailable", "args": []})
            rows = SERVER_PROFILES + ([strata_server()] if strata_on() else []) + (
                [LONG_POOL_ROW] if STATE["pool"] == "long" else []
            )
            models = {r["id"]: r.get("name", r["id"]) for r in MODEL_PROFILES}
            if STATE["twoforms"] != "off":
                models[TWO_FORMS_ID] = TWO_FORMS_NAME
            if STATE["placement"] == "long":
                models[LONG_LABEL] = PLACEMENT_LONG_NAME
            if strata_on():
                # Brief 98d: the Strata profile, its configurations' original and
                # the server name the Strata states read (not in the names store
                # otherwise, so the page would show its names-unread state).
                models.setdefault("strata-a", "strata-a")
            return self.json(
                200,
                {
                    "server": {r["id"]: r.get("name", r["id"]) for r in rows},
                    "instance": {
                        r["id"]: r.get("name", r["id"]) for r in instance_profiles()
                    },
                    "model": models,
                },
            )
        # Brief 26 section 0 (the states `instance-profiles` and
        # `instance-profiles-new` of check.js): the instance profile pool, in
        # file order. The check opens the create form and reads it; it never
        # presses Create, so the pool never changes.
        if p == "/api/profiles/instance":
            if STATE["listread"] == "empty":
                return self.json(200, {"rows": []})
            if STATE["listread"] == "down":
                return self.json(503, {"key": "client-unavailable", "args": []})
            return self.json(
                200,
                {"rows": [instance_profile_row(r) for r in pool_rows(instance_profiles())]},
            )
        # Brief 26 slice IP6b (fe/briefs/api-contract.md IP4, the states
        # `instance-profile`, `instance-profile-add` and `instance-profile-remove`
        # of check.js): one profile's page. The body is `{id, server, models:
        # [{id, keys, values}], usedBy, revision}`, read off the pool above and
        # PROFILE_ENTRIES (86.1: a row's `values` is the entry route's values,
        # entry_values(count) of that entry);
        # `revision` is a constant, as only the entry's save
        # sends one (IP4's "Revisions"). `/api/profiles/instance/<id>` has four
        # slashes; the model routes below have six.
        if p.startswith("/api/profiles/instance/") and p.count("/") == 4:
            pid = unquote(p.split("/")[4])
            row = next((r for r in instance_profiles() if r["id"] == pid), None)
            if row is None:
                return self.json(
                    404, {"key": "no-instance-profile-named", "args": [pid]}
                )
            return self.json(
                200,
                {
                    "id": row["id"],
                    "name": row["id"],
                    "server": row["server"],
                    "models": [
                        {
                            "id": m,
                            "keys": len(entry_values_of(pid, m)),
                            "enabled": entry_enabled(pid, m),
                            "values": entry_values_of(pid, m),
                        }
                        for m in profile_models(row)
                    ]
                    + [shadow_row(x) for x in SHADOWS if x["profile"] == pid]
                    + [shadow_row(x) for x in strata_cfgs(pid)],
                    "usedBy": row["usedBy"],
                    "revision": "rev-" + row["id"],
                },
            )
        # Brief 26 slice IP6c (26.10, the states `instance-profile-entry`,
        # `model-profile-blocks` and `model-profile-placement` of check.js): one
        # model of one instance profile, the page the placement keys moved to.
        # `/api/profiles/instance/<p>/models/<m>` has six slashes, as the DELETE
        # of the entry does; the body is `{profile, server, model, values,
        # revision}` (fe/briefs/api-contract.md IP4), the `values` the placement
        # keys of `crates/core/src/checks.rs`, in the two shapes the moved states
        # read (`split=layer` and `ot=1`, as for the model profile above).
        if (
            p.startswith("/api/profiles/instance/")
            and p.count("/") == 6
            and p.split("/")[5] == "models"
        ):
            pid = unquote(p.split("/")[4])
            model = unquote(p.split("/")[6])
            row = next((r for r in instance_profiles() if r["id"] == pid), None)
            if row is not None and strata_cfg(pid, model) is not None:
                return self.json(200, strata_entry_doc(strata_cfg(pid, model)))
            shadow = shadow_of(pid, model)
            if row is None or (shadow is None and model not in profile_models(row)):
                return self.json(
                    404, {"key": "no-instance-profile-model", "args": [model]}
                )
            cfg = strata_cfg(pid, model)
            if cfg is not None:
                return self.json(200, strata_entry_doc(cfg))
            # The entry's own id is `model` (the bff's held.model); a Shadow's
            # original is its shadowOf.id. `entry_id` keeps the address's id.
            entry_id = model
            if shadow is not None:
                model = shadow["model"]
            if (
                STATE["copygone"] == "1"
                and len(row["models"]) > 1
                and model == row["models"][1]
            ):
                return self.json(
                    404, {"key": "no-instance-profile-model", "args": [model]}
                )
            values = entry_values_of(pid, model)
            if STATE["split"] == "layer":
                # The file's mode, where the GPU card's block controls show
                # (brief 19, 19 G.4): `split-mode` absent, the ratio the facts
                # read projects to blocks.
                values.pop("split-mode", None)
                values["tensor-split"] = "40,25"
            if STATE["ot"] == "1":
                # Brief 21: the Tensor placement card's three rules.
                values["override-tensor"] = OT_RULES
            moved = STATE["conflict"] == "1" and STATE["moved"] == "1"
            if moved:
                # Brief 41: the entry as another page saved it.
                values["device"] = "ROCm0"
                values.pop("tensor-split", None)
                values["n-cpu-moe"] = "12"
            if STATE["edevice"] == "none":
                # Brief 67 (DV.9): the entry names no GPU, no split.
                for key in ("device", "split-mode", "tensor-split"):
                    values.pop(key, None)
            return self.json(
                200,
                {
                    "profile": pid,
                    "server": row["server"],
                    "model": entry_id,
                    "values": values,
                    "revision": "rev-entry-2" if moved else "rev-entry",
                    "enabled": entry_enabled(pid, entry_id),
                    **({} if shadow is None else {"name": shadow["name"], "shadowOf": {"id": model, "name": model}}),
                    **({"engine": "strata", "engineAvailable": engine_available()} if row.get("engine") == "strata" else {}),
                },
            )
        # Brief 16 slice 17a: a server profile's own page. The document is
        # today's server document plus `instance`, the instance that runs it.
        # `/api/profiles/server/<id>` has four slashes (the model profile route
        # above is the same shape), and the refusal key is the bff's
        # `client-no-server-profile` (fe/briefs/api-contract.md), the one the
        # page maps to server-profile-not-found.
        if p.startswith("/api/profiles/server/") and p.count("/") == 4:
            pid = unquote(p.split("/")[4])
            if pid == "strata-edge" and strata_on():
                return self.json(200, strata_doc())
            if pid == "default":
                doc = dict(SERVER_DOC)
                if STATE["devices"] == "pick":
                    doc["values"] = dict(SERVER_DOC["values"], Devices="ROCm0,Gone0")
                if STATE["devices"] == "cpu":
                    # Brief 67 (DB.12, the states `instance-profile-entry-devices-cpu`
                    # of check.js): Devices none, the server profile runs on the CPU.
                    doc["values"] = dict(SERVER_DOC["values"], Devices="none")
                if STATE["allreduce"] == "nccl":
                    doc["values"] = dict(doc["values"], CudaAllreduce="nccl")
                if STATE["ifname"] != "none":
                    # Brief 72: `ifname=<value>` saves a name in the
                    # Bootstrap interface, so the field's row shows it: a
                    # missing one when the interface list lacks it.
                    doc["values"] = dict(
                        doc["values"], NcclSocketIfname=STATE["ifname"]
                    )
                doc["instance"] = "default"
                doc["usedBy"] = server_used_by("default")
                doc["name"] = LONG_POOL_NAME if STATE["pname"] == "long" else pid
                if STATE["key"] == "withheld":
                    doc["withheld"] = ["OpencodeApiKey"]
                return self.json(200, doc)
            # Brief 16 slice 17b (the state `server-profile-delete` of check.js):
            # the widest profile of the `pool=long` list, the page the Confirm in
            # place opens on. The list says it runs nowhere, so the document
            # answers with `instance` null, as 17b.6 asks it to.
            if pid == LONG_TAG + "x":
                doc = dict(SERVER_DOC)
                doc["instance"] = None
                doc["usedBy"] = []
                doc["name"] = LONG_POOL_NAME
                return self.json(200, doc)
            return self.json(404, {"key": "client-no-server-profile", "args": [pid]})
        if p == "/api/downloads":
            if STATE["dlread"] == "held":
                time.sleep(HOLD_S)
            d = STATE["downloads"]
            if d not in ("finish", "spfinish", "copyfinish"):
                DOWNLOAD_READS["n"] = 0
            job = {
                "job": "dl00000001",
                "name": "qwen4-35b",
                "repo": "ggml-org/Qwen4-35B-A3B-GGUF",
                "profile": None,
                "error": None,
            }
            jobs = []
            sj = dict(job, name="Qwen3-27B", repo="", engine="strata", phase=None, shadow=None, shadowName=None)
            if d == "sprun":
                jobs = [dict(sj, state="running", done=3_200_000_000, total=5_000_000_000, phase="Building the draft layer")]
            elif d == "sprun0":
                jobs = [dict(sj, state="running", done=0, total=0)]
            elif d in ("spcancelled", "spdiscard"):
                jobs = [dict(sj, state="cancelled", done=3_200_000_000, total=5_000_000_000, phase="Fetching the draft layer")]
            elif d == "spfailed":
                jobs = [dict(sj, state="failed", done=0, total=0, error={"key": "download-failed", "args": ["the draft layer's weights could not be fetched from huggingface.co: connection reset by peer, after 3 retries"]})]
            elif d == "spfinish":
                DOWNLOAD_READS["n"] += 1
                if DOWNLOAD_READS["n"] == 1:
                    jobs = [dict(sj, state="running", done=3_200_000_000, total=5_000_000_000, phase="Building the draft layer")]
                else:
                    jobs = [dict(sj, state="done", done=5_000_000_000, total=5_000_000_000, profile="strata-a", shadow="strata-ip/a1b2c3d4", shadowName="Qwen 27B")]
            elif d == "copyfinish":
                DOWNLOAD_READS["n"] += 1
                if DOWNLOAD_READS["n"] == 1:
                    jobs = [dict(sj, state="running", done=3_200_000_000, total=5_000_000_000, phase="Building the draft layer", source=COPY_SOURCE)]
                else:
                    jobs = [dict(sj, state="done", done=5_000_000_000, total=5_000_000_000, profile="strata-a", shadow="strata-ip/a1b2c3d4", shadowName="Qwen 27B", source=COPY_SOURCE)]
            elif d == "spdone":
                jobs = [dict(sj, state="done", done=5_000_000_000, total=5_000_000_000, profile="strata-a", shadow="strata-ip/a1b2c3d4", shadowName="Qwen 27B")]
            if d == "running":
                jobs = [dict(job, state="running", done=13207024435, total=52613349376)]
            elif d == "starting":
                jobs = [dict(job, state="running", done=0, total=0)]
            elif d == "failed":
                reason = (
                    "the manager could not place the download at /var/lib/llama.cpp/models/"
                    + "very-long-folder-name-" * 3
                    + "shard-00001-of-00004.gguf: the path is refused"
                )
                jobs = [
                    dict(
                        job,
                        state="failed",
                        done=0,
                        total=52613349376,
                        error={"key": "download-failed", "args": [reason]},
                    )
                ]
            elif d == "cancelled":
                jobs = [dict(job, state="cancelled", done=13207024435, total=52613349376)]
            elif d == "finish":
                DOWNLOAD_READS["n"] += 1
                if DOWNLOAD_READS["n"] == 1:
                    jobs = [dict(job, state="running", done=13207024435, total=52613349376)]
                else:
                    jobs = [
                        dict(
                            job,
                            state="done",
                            done=52613349376,
                            total=52613349376,
                            profile=MODEL_PROFILES[0]["id"],
                        )
                    ]
            return self.json(200, {"jobs": jobs})
        # Brief 71 (LV7U, sections 6 and 8 of fe/briefs/71-log-screen.md): the
        # log screen's tail and download, shaped by `logs=` (STATE above). The
        # 200 shapes are the bff's (crates/bff/src/logs.rs `tail_answer`); the
        # download answers text/plain with an attachment disposition, one line
        # per log line, `<UTC time> <text>` or the text alone.
        if p.startswith("/api/logs/"):
            if p.endswith("/stream"):
                return self.log_stream(STATE["logstream"])
            mode = STATE["logs"]
            if mode == "held":
                time.sleep(HOLD_S)
            if mode == "404":
                return self.json(404, {"key": "log-unknown", "args": []})
            if mode == "unavailable":
                return self.json(503, {"key": "log-unavailable", "args": []})
            if mode == "failed":
                return self.json(502, {"key": "client-other", "args": []})
            if p.endswith("/download"):
                body = "\n".join(
                    f'{line["time"]} {line["text"]}' if line["time"] else line["text"]
                    for line in LOG_LINES
                ).encode()
                self.send_response(200)
                self.send_header("Content-Type", "text/plain; charset=utf-8")
                self.send_header(
                    "Content-Disposition",
                    'attachment; filename="instance-default-20261212T091403Z.log"',
                )
                self.send_header("Content-Length", str(len(body)))
                self.end_headers()
                self.wfile.write(body)
                return
            if mode == "empty":
                return self.json(200, {"lines": [], "cursor": None, "truncated": False})
            if mode == "truncated":
                return self.json(200, {"lines": LOG_LINES, "cursor": "s=5678", "truncated": True})
            if mode == "many":
                return self.json(200, {"lines": LOG_LINES * 14, "cursor": "s=5678", "truncated": False})
            return self.json(200, {"lines": LOG_LINES, "cursor": "s=5678", "truncated": False})
        if p == "/api/strata/scan":
            mode = STATE["scan"]
            if mode == "failed":
                return self.json(422, {"key": "strata-scan-failed", "args": ["strata-scan-why-bound"]})
            def build(title, family, missing):
                files = [
                    {"role": "shard1", "name": "Qwen3-27B-Q8_0-00001-of-00002.gguf", "path": "/m/a.gguf", "bytes": 29_000_000_000},
                    {"role": "vision", "name": "mmproj-Qwen3-27B-F16-with-a-long-file-name.gguf", "path": "/m/b.gguf", "bytes": 1_200_000_000},
                    {"role": "ple", "name": "Qwen3-27B-embedding-table-without-a-known-size.gguf", "path": "/m/c.gguf", "bytes": None},
                ]
                miss = [{"name": "Qwen3-27B-Q8_0-00002-of-00002.gguf", "role": "shard2", "bytes": 21_000_000_000}] if missing else []
                return {"family": family, "model": "/m/qwen/Qwen3-27B-Q8_0.gguf", "title": title, "custom": False,
                        "canStart": not missing, "files": files, "missing": miss,
                        "optionalMissing": [{"name": "mtp.gguf", "role": "mtp", "bytes": 5_000_000_000}],
                        "prepared": [{"what": "trunk view", "name": "qwen3-27b.native", "bytes": 24_000_000_000},
                                     {"what": "draft view", "name": "qwen3-27b.draft", "bytes": 2_000_000_000}]}
            builds = [build("Qwen3 27B", "qwen3", mode == "missing")]
            if mode in ("custom", "customnone"):
                # Brief 112 (SA112.6): a build outside the catalog: custom, cannot start, nothing missing.
                builds[0].update(custom=True, canStart=False, missing=[])
            if mode == "two":
                builds.append(build("Qwen3 27B Instruct", "qwen3", False))
            # Brief 116 (CL116.6): the catalog the scan serves; `custom` three titles (one holding ", "), `customnone` none.
            catalog = ["Qwen3.6 27B, Unsloth UD-Q8_K_XL", "Gemma 4 31B", "Coder 30B"] if mode == "custom" else []
            return self.json(200, {"builds": builds, "problems": [], "catalog": catalog})
        if p == "/api/profiles/model":
            if STATE["listread"] == "failed":
                return self.json(500, {"key": "client-other", "args": []})
            if STATE["listread"] == "503":
                return self.json(503, {"key": "client-unavailable", "args": []})
            if STATE["siblings"] == "1":
                rows = [
                    dict(r, engines=[{"id": "llama.cpp", "available": True}])
                    for r in MODEL_PROFILES if r["engine"] == "llama.cpp"
                ]
                return self.json(200, rows + sibling_rows())
            rows = (
                MODEL_PROFILES_USED_BY_LONG
                if STATE["usedby"] == "long"
                else MODEL_PROFILES
            )
            if STATE["modelpool"] == "empty":
                return self.json(200, [])
            if STATE["modelpool"] == "unnamed":
                return self.json(200, [{"id": "0badc0de", "usedBy": [], "model": "/m/0badc0de.gguf", "tags": [], "engines": [{"id": "llama.cpp", "available": True}]}])
            if STATE["stratamodels"] == "one":
                rows = rows + [{"id": "strata-a", "engine": "strata", "engineAvailable": True, "usedBy": [], "model": ""}]
            if STATE["twoforms"] != "off":
                rows = rows + [two_forms_row()]
            # NB7 (brief 121 MP121.1): every row carries `engines`, one entry per form;
            # `engine`, `engineAvailable` and `enabled` are retired (MP121.17).
            return self.json(
                200,
                [
                    dict(
                        {k: v for k, v in row.items() if k not in ("engine", "engineAvailable", "enabled")},
                        tags=model_tags(row["id"]),
                        engines=row.get("engines") if "engines" in row else [{"id": row["engine"].lower(), "available": row["engineAvailable"]}],
                    )
                    for row in rows
                ],
            )
        # Brief 22 slice 22C1 (22 C.10a, the state `model-profiles-new` of
        # check.js): the folder the Model file picker reads.
        if p == "/api/node/model-files":
            if STATE["files"] == "many":
                many = [
                    {
                        "path": f"{MODELS_DIR}/pool/model-{i:03d}-Q4_K_M.gguf",
                        "size": 1_000_000_000 + i,
                        "shards": 1,
                        "category": "pool",
                    }
                    for i in range(300)
                ]
                return self.json(200, dict(MODEL_FILES, files=many))
            return self.json(200, MODEL_FILES)
        # Brief 22 slice 22C2 (22 C.10a, the state `model-profiles-new-hf` of
        # check.js): the quants of the repo the Hugging Face half reads. The
        # stub answers the repo the fixture spells, whatever the page asks for,
        # so the state needs no query of its own.
        # Brief 38 slice 38S (38 S.12, the states `model-search-*` of check.js):
        # the repos a query finds, whatever the query is, with a gated one, a
        # MoE one with a long id and more than five quants (the `+N`), and one
        # with no update date. `empty` is `[]`, `ratelimited` the node's 429.
        if p == "/api/hf/search":
            if STATE["hfsearch"] == "empty":
                return self.json(200, HF_SEARCH_EMPTY)
            if STATE["hfsearch"] == "ratelimited":
                return self.json(429, {"key": "hf-rate-limited", "args": []})
            return self.json(200, HF_SEARCH)
        if p == "/api/hf/files":
            # Brief 33 E3 (the state `hf-repo-refused`): the repo is not shown.
            if STATE["hffiles"] == "refused":
                return self.json(404, {"key": "hf-repo-unavailable", "args": [HF_REPO]})
            if STATE["draftlist"] == "none-drafters":
                return self.json(200, dict(HF_FILES, drafters=[]))
            return self.json(200, HF_FILES)
        # The linked files of a model profile (brief 48, CM7c): one list for any id.
        # Brief 121 NB8b (MP121.6): the document of one model profile for every engine. The
        # profile of `twoforms=` is built above; any other is the per-engine document the
        # route below answers, translated (the neutral keys move out of its values).
        if p.startswith("/api/profiles/model/") and p.endswith("/document") and p.count("/") == 5:
            pid = unquote(p.split("/")[4])
            if pid in SIBLINGS and STATE["siblings"] == "1":
                if STATE["pickread"] == "hold":
                    time.sleep(HOLD_S)
                if STATE["pickread"] == "failed":
                    return self.json(503, {"key": "client-unavailable", "args": []})
                return self.json(200, sibling_document(pid))
            if pid == TWO_FORMS_ID and STATE["twoforms"] != "off":
                return self.json(200, two_forms_document())
            grabbed = []
            real = self.json
            self.json = lambda code, body: grabbed.append((code, body))
            self.path = self.path.replace("/document", "", 1)
            self.document_read = True
            try:
                self.do_GET()
            finally:
                del self.json
                self.document_read = False
            if not grabbed:
                return self.send_error(404, "no document of " + pid)
            code, body = grabbed[0]
            if code == 200 and isinstance(body, dict) and isinstance(body.get("values"), dict):
                body = document_of(body)
            return real(code, body)
        if p.startswith("/api/profiles/model/") and p.endswith("/files") and p.count("/") == 5:
            if unquote(p.split("/")[4]) == COPY_SOURCE and STATE["copy"] != "none":
                return self.json(200, {"files": copy_files()})
            if STATE["linked"] == "unread":
                return self.json(503, {"key": "client-unavailable", "args": []})
            return self.json(200, {"files": LINKED_FILES[STATE["linked"]]})
        # The facts of a model file (brief 19, section 0): the block counts and the
        # experts, read by the manager from the GGUF.
        if p.startswith("/api/profiles/model/") and p.count("/") == 5:
            pid = unquote(p.split("/")[4])
            if p.split("/")[5] == "model-info":
                if pid in SIBLINGS and STATE["siblings"] == "1":
                    info = dict(MODEL_INFO["info"], mtpHeads=0, architecture="qwen3", architectureKnown=True)
                    if SIBLINGS[pid]["blocks"] is not None:
                        info["blockCount"] = SIBLINGS[pid]["blocks"]
                    return self.json(200, dict(MODEL_INFO, info=info))
                if pid == MODEL_PROFILE_DOC["id"]:
                    arch = STATE["arch"]
                    info = dict(
                        MODEL_INFO["info"],
                        mtpHeads=4 if STATE["mtp"] == "1" else 0,
                        architecture="a-very-long-architecture-name-with-no-break-0123456789abcdefghij" if arch == "unknown" else "qwen3",
                        architectureKnown=False if arch == "unknown" else (None if arch == "nolist" else True),
                    )
                    return self.json(200, dict(MODEL_INFO, info=info))
                if pid == "strata-a" and strata_on() and STATE["stratasplit"] != "none":
                    return self.json(200, {
                        "model": "/var/lib/private-ai/strata/models/qwen.gguf",
                        "info": {"blockCount": 48, "moe": True, "expertCount": 256, "expertUsed": 8, "mtpHeads": 0},
                        "reason": None,
                    })
                return self.json(404, {"key": "no-model-profile-named", "args": [pid]})
        if p.startswith("/api/profiles/model/") and p.count("/") == 4:
            # MP121.17: the per-engine document is retired; only the document route
            # above reads these fixtures.
            if not getattr(self, "document_read", False):
                return self.json(404, {"key": "unknown-route", "args": []})
            pid = unquote(p.split("/")[4])
            if pid == COPY_SOURCE and STATE["copy"] != "none":
                return self.json(200, copy_profile_doc())
            if pid == "strata-a" and strata_on():
                return self.json(200, strata_model_doc())
            if pid == MODEL_PROFILE_DOC["id"]:
                doc = dict(MODEL_PROFILE_DOC)
                doc["origin"] = MODEL_ORIGIN[STATE["origin"]]
                # Brief 43 section 5: `spec=unknown` holds an unknown n-gram entry.
                if STATE["spec"] == "unknown":
                    doc["values"] = dict(doc["values"], **{"spec-type": "ngram-mod,ngram-foo,draft-mtp"})
                doc["name"] = LONG_POOL_NAME if STATE["pname"] == "long" else pid
                doc["tags"] = model_tags(pid)
                doc["shadows"] = model_shadows(pid)
                if STATE["split"] == "layer":
                    # The file's mode: `split-mode` absent, and a ratio of 40 and
                    # 25 the facts read projects to block counts (19 G.4).
                    values = {
                        k: v for k, v in doc["values"].items() if k != "split-mode"
                    }
                    values["tensor-split"] = "40,25"
                    doc["values"] = values
                if STATE["ot"] == "1":
                    # Brief 21: the Tensor placement state's three rules.
                    values = dict(doc["values"])
                    values["override-tensor"] = OT_RULES
                    doc["values"] = values
                if STATE["main"] == "url":
                    # Brief 51 (CM7h): a held model-url alone, a long unbroken value
                    # (51.10: the notice wraps it inside its border at 320 px).
                    values = {
                        k: v
                        for k, v in doc["values"].items()
                        if k not in ("model", "mmproj", "hf-repo")
                    }
                    values["model-url"] = (
                        f"https://huggingface.co/{HF_REPO}/resolve/main/gemma-3-1b-it-Q4_K_M.gguf"
                    )
                    doc["values"] = values
                if STATE["main"] == "repo":
                    # Brief 49 (CM7e): a held download, the main model's hf-repo and
                    # no file of its own (the page offers no Hugging Face choice).
                    values = {
                        k: v
                        for k, v in doc["values"].items()
                        if k not in ("model", "mmproj")
                    }
                    values["hf-repo"] = f"{HF_REPO}:Q4_K_M"
                    doc["values"] = values
                if STATE["draft"] == "mtp":
                    values = {
                        k: v for k, v in doc["values"].items() if k != "model-draft"
                    }
                    values["spec-type"] = "draft-mtp"
                    doc["values"] = values
                if STATE["ple"] == "1":
                    doc["values"] = dict(
                        doc["values"],
                        ple="/var/lib/private-ai/models/qwen/Qwen3-27B-per-layer-ngram-embeddings-extra-long-name-00001-of-00002.gguf",
                    )
                if STATE["ple"] == "2":
                    doc["values"] = dict(
                        doc["values"],
                        ple="/var/lib/private-ai/models/qwen/Qwen3-27B-per-layer-ngram-embeddings-extra-long-name-00001-of-00002.gguf,/var/lib/private-ai/models/qwen/Qwen3-27B-second-per-layer-table-extra-long-name-00002-of-00002.gguf",
                    )
                if STATE["main"] == "repo" and STATE["draft"] == "repo":
                    # Brief 49 (CM7e): a held draft download, hf-repo-draft alone.
                    values = {
                        k: v for k, v in doc["values"].items() if k != "model-draft"
                    }
                    values["hf-repo-draft"] = HF_REPO
                    doc["values"] = values
                if STATE["main"] == "repo" and STATE["projector"] == "url":
                    # Brief 49 (CM7e): a held projector download, mmproj-url alone.
                    values = {
                        k: v for k, v in doc["values"].items() if k != "mmproj"
                    }
                    values["mmproj-url"] = HF_FILES["projectors"][0]["url"]
                    doc["values"] = values
                if STATE["main"] == "file" and STATE["projector"] == "none":
                    # 40 F.2 (advice 1): a file main model with no projector,
                    # for the repo typed in the edit.
                    doc["values"] = {
                        k: v for k, v in doc["values"].items() if k != "mmproj"
                    }
                if STATE["used"] == "1":
                    # Brief 22 slice IP5 (IP5.6): the profile an instance profile
                    # lists, the page whose Delete is switched off.
                    doc["usedBy"] = ["default"]
                if STATE["used"] == "2":
                    # Brief 85 (85.4): listed by two instance profiles, so the
                    # note links each entry of the model.
                    doc["usedBy"] = ["default", "coder"]
                if (
                    STATE["conflict"] == "1"
                    and STATE["moved"] == "1"
                    and STATE["main"] == "repo"
                ):
                    # 40 F.13: the repo, the projector and the draft changed there.
                    values = dict(doc["values"])
                    values["hf-repo"] = f"{HF_REPO}:Q8_0"
                    values["mmproj-url"] = HF_FILES["projectors"][1]["url"]
                    values["hf-repo-draft"] = HF_REPO
                    values["model-draft"] = "gemma-3-1b-it-Q3_K_S.gguf"
                    values["spec-type"] = "draft-simple"
                    doc["values"] = values
                    doc["revision"] = "r2"
                elif STATE["conflict"] == "1" and STATE["moved"] == "1":
                    # Brief 41: the profile as another page saved it.
                    values = dict(doc["values"])
                    values["model"] = "/m/qwen/Qwen3-27B-Q6_K.gguf"
                    values["chat-template-kwargs"] = '{"enable_thinking":false}'
                    values["temp"] = "0.6"
                    doc["values"] = values
                    doc["revision"] = "r2"
                return self.json(200, doc)
            return self.json(404, {"key": "no-model-profile-named", "args": [pid]})
        return super().do_GET()

    def do_PUT(self):
        p = urlparse(self.path).path
        # The body is drained even where the route is not served, so a write
        # never sits in a socket nobody reads.
        length = int(self.headers.get("Content-Length") or 0)
        body = self.rfile.read(length) if length else b""
        # MP121.17: the per-engine save is retired.
        if p.startswith("/api/profiles/model/") and p.count("/") == 4:
            return self.json(404, {"key": "unknown-route", "args": []})
        # Brief 121 NB8b (MP121.10): a save of the document route. `dput=422` refuses
        # Temperature (`part` model, nothing written); otherwise the new revision.
        if p.startswith("/api/profiles/model/") and p.endswith("/document") and p.count("/") == 5:
            if STATE["dput"] == "409":
                STATE["moved"] = "1"
                return self.json(409, {"key": "model-profile-changed-elsewhere", "args": []})
            if STATE["dput"] == "422":
                return self.json(422, {"key": "strata-sampling-out-of-range", "args": ["temperature", "-1"], "field": "temperature", "part": "model", "saved": []})
            if STATE["conflict"] != "1" and STATE["draftput"] == "none" and STATE["specput"] != "1":
                return self.json(200, {"revision": "doc-r2", "running": [], "notConverged": []})
            # `conflict=`, `draftput=` and `specput=` answer below, as they do for the
            # per-engine document.
            p = p.removesuffix("/document")
        # Brief 58 GS.12: the Gateway page's Switch, shaped by `gatewayput=`.
        if p == "/api/gateway/enabled" and STATE["gatewayput"] != "none":
            try:
                on = bool(json.loads(body or b"{}").get("enabled"))
            except ValueError:
                on = False
            mode = STATE["gatewayput"]
            if mode == "down":
                return self.json(503, {"key": "client-unavailable", "args": []})
            if mode == "notinstalled":
                GATEWAY_STORED.update({"installed": False, "enabled": False, "state": "inactive"})
                return self.json(422, {"key": "gateway-not-installed", "args": []})
            # The answer carries the unit's `open` word (brief 68 NK2, section
            # 8.2), as the read's does.
            if mode == "failed":
                GATEWAY_STORED.update({"installed": True, "enabled": True, "state": "failed"})
                return self.json(200, {"installed": True, "enabled": True, "state": "activating", "open": STATE["gwopen"]})
            GATEWAY_STORED.update({"installed": True, "enabled": on, "state": "active" if on else "inactive"})
            return self.json(200, {"installed": True, "enabled": on, "state": "activating" if on else "deactivating", "open": STATE["gwopen"]})
        # Brief 68 section 8.2, 75 section 8, 77 section 8: `gqput=` shapes the
        # limits' saves on their own (the states
        # `settings-gateway-settings-refused` and
        # `settings-gateway-keepalive-refused` of check.js): `ok` (the bff's
        # 204, the figures stored), `inflight` (the fixed 422 of a refused
        # figure), `ttl` (the fixed 422 of a refused stickiness, 75 AT.7),
        # `kaidle` (the fixed 422 of a refused keepalive idle, 77 KA.8),
        # `clash` (409 once, the fresh line stored, later writes landing) or
        # `down` (503). `none` leaves the route to `settingsput=`.
        if p == "/api/settings/gateway" and STATE["gqput"] != "none":
            mode = STATE["gqput"]
            if mode == "down":
                return self.json(503, {"key": "client-unavailable", "args": []})
            if mode == "inflight":
                return self.json(422, {"key": "gateway-in-flight-invalid", "args": ["2000"], "field": "inFlight"})
            if mode == "ttl":
                return self.json(422, {"key": "gateway-affinity-ttl-invalid", "args": ["60000"], "field": "affinityTtl"})
            if mode == "kaidle":
                return self.json(422, {"key": "gateway-keepalive-idle-invalid", "args": ["9"], "field": "keepaliveIdle"})
            if mode == "switch":
                return self.json(422, {"key": "gateway-switch-invalid", "args": ["switchStay", "0", "86400", "90000"], "field": "switchStay"})
            if mode == "clash" and "queueLength" not in GATEWAY_CONFLICT_STORED:
                GATEWAY_CONFLICT_STORED["queueLength"] = 512
                return self.json(409, {"key": "node-setting-changed", "args": []})
            try:
                value = json.loads(body or b"{}").get("value", {})
            except ValueError:
                value = {}
            if not isinstance(value, dict):
                value = {}
            for name in ("inFlight", "queueLength", "queueWait", "bodySize", "affinityTtl", "keepalive", "keepaliveIdle", "keepaliveInterval", "keepaliveCount",
                         "switchStay", "switchIdle", "switchWait", "switchHeld", "switchCooling", "switchClose", "switchStop", "switchStart", "switchRetryAfter"):
                if name in value:
                    GATEWAY_FIGS_STORED[name] = value[name]
            GATEWAY_REV[0] = "g2"
            self.send_response(204)
            self.end_headers()
            return
        # Brief 68 GQ.5: the Gateway page's one Save, PUT /api/settings/gateway.
        # The value holds only what changed: the address (bind and port
        # together) and the limits that moved. Shaped by `settingsput=` like
        # the Network page's saves (55 NS4c.12); the success is the bff's 204
        # with no body (68 GQ.7).
        if p == "/api/settings/gateway" and STATE["settingsput"] != "none":
            try:
                value = json.loads(body or b"{}").get("value", {})
            except ValueError:
                value = {}
            if not isinstance(value, dict):
                value = {}
            mode = STATE["settingsput"]
            if mode == "down":
                return self.json(503, {"key": "client-unavailable", "args": []})
            if mode == "unavailable":
                return self.json(422, {"key": "node-listen-unavailable", "args": [str(value.get("port", ""))], "field": "gateway.listen"})
            if (
                mode == "conflict"
                and "gateway.listen" in CONFLICT_STORED
                and "gateway.listen" not in SETTINGS_STORED
            ):
                # The clash (55 NS4c.9): the first write of a section that
                # changes elsewhere answers the 409 and stores the fresh line;
                # later ones store what was sent and answer the 204.
                SETTINGS_STORED["gateway.listen"] = CONFLICT_STORED["gateway.listen"]
                return self.json(409, {"key": "node-setting-changed", "args": []})
            if isinstance(value.get("bind"), str) and isinstance(value.get("port"), int):
                SETTINGS_STORED["gateway.listen"] = {"bind": value["bind"], "port": value["port"]}
            for name in ("inFlight", "queueLength", "queueWait", "bodySize", "affinityTtl", "keepalive", "keepaliveIdle", "keepaliveInterval", "keepaliveCount",
                         "switchStay", "switchIdle", "switchWait", "switchHeld", "switchCooling", "switchClose", "switchStop", "switchStart", "switchRetryAfter"):
                if name in value:
                    GATEWAY_FIGS_STORED[name] = value[name]
            GATEWAY_REV[0] = "g2"
            self.send_response(204)
            self.end_headers()
            return
        # Brief 55 NS4c.12: a save of the Network page, shaped by `settingsput=`.
        if p.startswith("/api/settings/") and STATE["settingsput"] != "none":
            setting = p[len("/api/settings/"):]
            try:
                sent = json.loads(body or b"{}").get("value", "")
            except ValueError:
                sent = ""
            mode = STATE["settingsput"]
            if mode == "moved" and setting == "web.listen":
                STATE["session"] = "out"
                return self.json(200, {"url": "http://[fd12:3456:789a:1::abcd]:23611/"})
            if mode == "same" and setting == "web.listen":
                SETTINGS_STORED[setting] = sent or None
                self.send_response(204)
                self.send_header("Content-Length", "0")
                self.end_headers()
                return
            if mode == "down":
                return self.json(503, {"key": "client-unavailable", "args": []})
            if mode == "hold":
                return self.json(422, {"key": "engine-ports-hold-component", "args": ["23590-23610", "private-ai-bff", "23601"], "field": setting})
            if mode == "unavailable":
                return self.json(422, {"key": "node-listen-unavailable", "args": [sent], "field": setting})
            # Brief 65 NS6c.12: the models folder's own save refusals, shaped by
            # `settingsput=`; the 422s name the field, the busy 409 names none.
            # Brief 133 133.6: the session timeout refused by the server.
            if mode == "sessionbad":
                return self.json(422, {"key": "session-idle-invalid", "args": [sent, "15", "1440"], "field": "web.session-idle"})
            if mode == "dirmissing":
                return self.json(422, {"key": "node-models-dir-missing", "args": [sent], "field": "node.models-dir"})
            if mode == "dirnoaccess":
                return self.json(422, {"key": "node-models-dir-no-access", "args": [sent, "private-ai"], "field": "node.models-dir"})
            if mode == "dirbusy":
                return self.json(409, {"key": "node-models-dir-busy", "args": []})
            # Brief 125: the Windows refusals the UX states read.
            if mode == "dirlink":
                return self.json(422, {"key": "node-models-dir-link", "args": [sent, "E:\\shared-storage\\llama-models\\quantized-gguf-collection-2026-12"], "field": "node.models-dir"})
            if mode == "dirnoread":
                return self.json(422, {"key": "node-models-dir-services-no-read", "args": [sent], "field": "node.models-dir"})
            # The clash (55 NS4c.9, 65 NS6c.7): the first write of a section that
            # changes elsewhere answers the 409 and stores the fresh value, later
            # ones store what was sent and answer 200.
            if (
                mode == "conflict"
                and setting in CONFLICT_STORED
                and setting not in SETTINGS_STORED
            ):
                SETTINGS_STORED[setting] = CONFLICT_STORED[setting]
                return self.json(409, {"key": "node-setting-changed", "args": []})
            SETTINGS_STORED[setting] = sent or None
            return self.json(200, {})
        # Brief 96 (96.23, the states `ip-enabled-*` and `entry-enabled` of
        # check.js): the entry's switch, PUT .../models/{m}/enabled, answers the
        # write with `running` the default instance (the restart offer names it),
        # or 403 with `enable=refuse`.
        if p.startswith("/api/profiles/instance/") and p.endswith("/enabled") and p.count("/") == 7:
            if STATE["enable"] == "refuse":
                return self.json(403, {"key": "session-not-administrator", "args": []})
            return self.json(200, {"running": ["default"], "notConverged": []})
        # Brief 41: a save that meets a change elsewhere (`conflict=1`).
        if STATE["conflict"] == "1" and (
            (p.startswith("/api/profiles/model/") and p.count("/") == 4)
            or (p.startswith("/api/profiles/instance/") and p.count("/") == 6)
        ):
            STATE["moved"] = "1"
            key = (
                "model-profile-changed-elsewhere"
                if p.startswith("/api/profiles/model/")
                else "stale-revision"
            )
            return self.json(409, {"key": key, "args": []})
        # Brief 40 (40 F.12): a draft refusal of the model profile save.
        if (
            STATE["draftput"] != "none"
            and p.startswith("/api/profiles/model/")
            and p.count("/") == 4
        ):
            key = STATE["draftput"]
            field = "hf-repo-draft" if key == "model-profile-draft-needs-file" else "model-draft"
            args = {
                "model-profile-draft-not-in-repo": [HF_REPO, "x.gguf"],
                "model-profile-draft-is-model": ["gemma-3-1b-it-Q4_K_M.gguf"],
                "model-profile-draft-spec-type": ["", "draft-simple"],
                "model-profile-draft-needs-file": [HF_REPO],
            }.get(key, [])
            return self.json(422, {"key": key, "args": args, "field": field, "part": "llama.cpp", "saved": []})
        # Brief 43 section 5: `specput=1` refuses an unknown n-gram entry on spec-type.
        if (
            STATE["specput"] == "1"
            and p.startswith("/api/profiles/model/")
            and p.count("/") == 4
        ):
            return self.json(
                422,
                {
                    "key": "not-one-of",
                    "args": [
                        "spec-type",
                        "ngram-mod,ngram-foo",
                        "none, draft-mtp, draft-dflash, draft-dspark, draft-simple, ngram-mod, ngram-simple, ngram-map-k, ngram-map-k4v, ngram-cache",
                    ],
                    "field": "spec-type",
                    "part": "llama.cpp",
                    "saved": [],
                },
            )
        # Brief 28 V2f.7 (the state `server-profile-rename-taken` of check.js):
        # the server profile's name is refused 409 for the name `fast` and saved
        # (204) otherwise; the model profile's name is saved with nothing
        # running (200), as the manager answers it.
        if p.startswith("/api/profiles/server/") and p.endswith("/name") and p.count("/") == 5:
            if json.loads(body or b"{}").get("name") == "fast":
                return self.json(409, {"key": "profile-name-taken", "args": ["fast"], "field": "name"})
            self.send_response(204)
            self.end_headers()
            return
        if p.startswith("/api/profiles/model/") and p.endswith("/name") and p.count("/") == 5:
            return self.json(200, {"running": [], "notConverged": []})
        # Brief 91 (91.1 to 91.6, the states `instance-profile-entry-name-*` of
        # check.js): the entry's save of the name. `display-name` in `values`
        # renames the Shadow the next read answers; `ename=taken` refuses it with
        # the bff's 409 and `ename=invalid` with 422, both with field `name`.
        if (
            p.startswith("/api/profiles/instance/")
            and p.count("/") == 6
            and p.split("/")[5] == "models"
        ):
            pid = unquote(p.split("/")[4])
            model = unquote(p.split("/")[6])
            sent = json.loads(body or b"{}").get("values", {})
            if "same-as" in sent:
                if STATE["same"] == "gone":
                    return self.json(422, {"key": "no-model-profile-named", "args": [sent["same-as"]], "field": "model"})
                if STATE["same"] == "twice":
                    return self.json(422, {"key": "strata-expert-profile-save-twice", "args": []})
                unfit = [{"instance": "default", "key": "model-profile-over-memory", "args": [sent["same-as"], "default", "40000", "32000"]}] if STATE["same"] == "unfit" else []
                running = ["default"] if STATE["same"] in ("running", "unfit") else []
                return self.json(200, {"revision": "rev-entry-saved", "running": running, "notConverged": unfit})
            if "display-name" in sent:
                if STATE["ename"] == "taken":
                    return self.json(409, {"key": "profile-name-taken", "args": [], "field": "name"})
                if STATE["ename"] == "invalid":
                    return self.json(422, {"key": "invalid-model-profile-id", "args": [], "field": "name"})
                shadow = shadow_of(pid, model)
                if shadow is not None:
                    shadow["name"] = sent["display-name"]
            running = (["0f902a3d"] if STATE["strataactive"] == "1" else ["default"]) if STATE["ename"] == "running" and "display-name" in sent else []
            return self.json(200, {"revision": "rev-entry-saved", "running": running, "notConverged": []})
        # Brief 16 slice 17f, as its 17f2 moves the form to the heading (17f2.10,
        # the state `instance-name-edit` of check.js): the display name form
        # saves the label here, and the bff's reply is 204. The check opens the
        # form and reads it; it never presses Save, so the answer is a plain 204.
        if p.startswith("/api/instances/") and p.count("/") == 4 and p.endswith("/label"):
            self.send_response(204)
            self.end_headers()
            return
        # Brief 127 (the On request states of check.js): the mark is echoed, and
        # the turns are written unless `turns=boot` refuses them. The stub's
        # rows are fixed, so the next read answers them as before.
        if p.startswith("/api/instances/") and p.count("/") == 4 and p.endswith("/start-on-request"):
            return self.json(200, {"enabled": json.loads(body or b"{}").get("enabled")})
        if p.startswith("/api/instances/") and p.count("/") == 4 and p.endswith("/turns"):
            if STATE["turns"] == "boot":
                return self.json(409, {"key": "exclusive-group-boot", "args": ["NemoChonk Strata", "turns-0f902a3d"]})
            self.send_response(204)
            self.end_headers()
            return
        # Brief 26 slice IP6f (26.13, fe/briefs/api-contract.md IP4d, the state
        # `instance-page` of check.js): the instance profile switch of the
        # instance page. The body is `{"instanceProfile": <id>}` and the answer
        # is the affected answer. Brief 90 slice 90a (the state
        # `instance-profile-switch-done`): the record takes the profile written,
        # so the next read of the instance names it. `running` is empty, as the
        # stub starts nothing.
        if p.startswith("/api/instances/") and p.endswith("/profile"):
            STATE["iprofile"] = json.loads(body or b"{}").get("instanceProfile", STATE["iprofile"])
            return self.json(200, {"running": [], "notConverged": []})
        # Brief 26 slice IP6f (26.14, the state `instance-address` of check.js):
        # the address save. The body is `{"hostname", "port"}` and the answer is
        # the affected answer. The check reads the fields and never presses
        # Save, so the record stays.
        if p.startswith("/api/instances/") and p.endswith("/address"):
            return self.json(200, {"running": [], "notConverged": []})
        # Brief 16 slice 17a (17a.7): the Server form of a profile's page saves
        # to this address, and the bff's reply is the file's revision and whether
        # the instance that runs it is up. The check has no manager and starts
        # nothing, so `running` is false; the save bar then reads save-saved.
        if p.startswith("/api/profiles/server/") and p.count("/") == 4:
            pid = unquote(p.split("/")[4])
            if pid == "default":
                # Brief 30 N2 (the state `server-profile-saved-unfit` of check.js):
                # `unfit=1` answers the save with one row, for the `default`
                # instance, and no running instance.
                rows = []
                running = False
                if STATE["unfit"] == "1":
                    rows = [{"instance": "default", "key": "model-profile-over-memory", "args": [UNFIT_MODEL, "default", "2048", "1024"]}]
                # Brief 30 N3.10 (the state `server-profile-saved-unfit-many`):
                # `unfit=2` answers two rows, for `default` and for the instance
                # labelled LONG_LABEL of `list=many`, and `default` runs, so the
                # bar offers its Restart.
                if STATE["unfit"] == "2":
                    rows = [
                        {"instance": "default", "key": "model-profile-over-memory", "args": [UNFIT_MODEL, "default", "2048", "1024"]},
                        {"instance": MANY_ID, "key": "model-profile-over-memory", "args": [UNFIT_MODEL, MANY_ID, "2048", "1024"]},
                    ]
                    running = ["default"]
                if STATE["restart2"] == "1":
                    rows = []
                    running = ["default", MANY_ID]
                return self.json(
                    200, {"revision": SERVER_DOC["revision"], "running": running, "notConverged": rows}
                )
            return self.json(404, {"key": "client-no-server-profile", "args": [pid]})
        # Brief 16 slice 17e (the state `instance-models` of check.js): the
        # section's two writes. The check reads the section and never presses a
        # control, so the answers are the plain ones: the pool-wide write says
        # nothing needs a restart, and a row write answers the row it was asked
        # about (fe/briefs/api-contract.md 878).
        if p.startswith("/api/instances/") and p.endswith("/profiles/model"):
            return self.json(200, {"running": False})
        if p.startswith("/api/instances/") and p.count("/") == 6:
            parts = p.split("/")
            if parts[4:6] == ["profiles", "model"]:
                pid = unquote(parts[6])
                for row in INSTANCE_MODELS["profiles"]:
                    if row["id"] == pid:
                        return self.json(
                            200, {"effective": dict(row), "running": False}
                        )
                return self.json(
                    404, {"key": "no-model-profile-named", "args": [pid]}
                )
        # Brief 22 slice IP5 (IP5.0): the switch route is gone. A write to it
        # answers 404, as the bff does: the model profile is no longer switched
        # on or off, it is used by an instance profile or not.
        if p.startswith("/api/profiles/model/") and p.endswith("/enabled"):
            return self.json(404, {"key": "client-no-route", "args": [p]})
        # Brief 26 slice IP6b (26.6, fe/briefs/api-contract.md IP4, the state
        # `instance-profile` of check.js): the section's switch. The body is
        # `{"server"}`, with no revision, and the answer is the affected answer.
        # The profile an id does not name is the manager's 404, and a server
        # profile the pool has not got is 422 with `field` server (IP4's table).
        # The check opens the field and reads it; it never presses the verb, so
        # the pool stays: `running` is empty, as the stub starts nothing.
        if p.startswith("/api/profiles/instance/") and p.endswith("/server"):
            parts = p.split("/")
            pid = unquote(parts[4])
            row = next((r for r in instance_profiles() if r["id"] == pid), None)
            if row is None:
                return self.json(
                    404, {"key": "no-instance-profile-named", "args": [pid]}
                )
            try:
                server = json.loads(body)["server"]
            except (ValueError, KeyError):
                return self.json(400, {"key": "invalid-request", "args": []})
            if not any(s["id"] == server for s in SERVER_PROFILES):
                return self.json(
                    422,
                    {"key": "no-server-profile-named", "args": [server], "field": "server"},
                )
            row["server"] = server
            return self.json(200, {"running": [], "notConverged": []})
        return self.send_error(404, "no PUT of " + p)

    def do_POST(self):
        p = urlparse(self.path).path
        # The body is drained even where the route is not served, so a write
        # never sits in a socket nobody reads.
        length = int(self.headers.get("Content-Length") or 0)
        body = self.rfile.read(length) if length else b""
        # Brief 16 slice 17b (17b.4, the state `server-profiles-new` of
        # check.js): the list page creates a profile here, and the bff's reply
        # is 201 with the new id. The check opens the form and reads it; it
        # never presses Create, so the answer is a plain 201.
        # Brief 56 (the state `server-profile-restart-offer-clears` of
        # check.js): an instance's restart is sent, the bff's 204; the check
        # starts nothing.
        # Brief 61 GK.9 to GK.11: a key's create, shaped by `gwkeys=`.
        if p == "/api/gateway/keys":
            mode = STATE["gwkeys"]
            if mode == "broken":
                return self.json(502, {"key": "api-key-record-invalid", "args": ["Sha256"]})
            if mode == "full":
                return self.json(409, {"key": "api-keys-full", "args": ["64"]})
            if mode == "badname":
                return self.json(
                    422, {"key": "api-key-name-invalid", "args": [], "field": "name"}
                )
            try:
                name = json.loads(body)["name"]
            except (ValueError, KeyError, TypeError):
                return self.json(400, {"key": "request-malformed", "args": []})
            GW_KEYS_ADDED[:] = [dict(GW_KEY_MADE, name=name)]
            key = "pai_5c0ffee1_" + hashlib.sha256(b"gk2b").hexdigest()
            return self.json(201, {"id": "5c0ffee1", "key": key})
        if p.startswith("/api/instances/") and p.endswith("/restart"):
            if STATE["rfail"] == "1":
                return self.json(502, {"key": "client-service-failed", "args": []})
            self.send_response(204)
            self.end_headers()
            return
        if p == "/api/profiles/server":
            try:
                sent = json.loads(body)
                new_id = hashlib.sha256(sent["name"].encode("utf-8")).hexdigest()[:8]
            except (ValueError, KeyError, TypeError, AttributeError):
                return self.json(400, {"key": "server-profile-malformed", "args": []})
            # Brief 26 CP.0: `from` copies a profile of the pool; a source the
            # pool lacks is the 422 with `field` from.
            source = sent.get("from")
            if source is not None and not any(r["id"] == source for r in SERVER_PROFILES):
                return self.json(
                    422, {"key": "no-server-profile-named", "args": [source], "field": "from"}
                )
            return self.json(201, {"id": new_id})
        # Brief 26 section 0 (the state `instance-profiles-new` of check.js):
        # the list page creates an instance profile here, and the bff's reply
        # is 201 with the new id. The check opens the form and reads it; it
        # never presses Create, so the answer is a plain 201.
        if p == "/api/profiles/instance":
            try:
                sent = json.loads(body)
                new_id = hashlib.sha256(sent["name"].encode("utf-8")).hexdigest()[:8]
            except (ValueError, KeyError, TypeError, AttributeError):
                return self.json(400, {"key": "invalid-instance-profile-id", "args": []})
            # Brief 26 CP.0: `{id, from}` copies an instance profile; `server`
            # and `from` together are refused, a missing source is the 422 with
            # `field` from.
            source = sent.get("from")
            if source is not None and "server" in sent:
                return self.json(
                    422,
                    {"key": "instance-profile-bad-source", "args": [], "field": "values"},
                )
            if source is not None and not any(r["id"] == source for r in INSTANCE_PROFILES):
                return self.json(
                    422,
                    {"key": "no-instance-profile-named", "args": [source], "field": "from"},
                )
            return self.json(201, {"id": new_id})
        # Brief 16 slice 17c (17c.4, the state `instances-new` of check.js): the
        # Overview's list creates an instance here, and the bff's reply is 201
        # with the new id. Brief 26 IP6f (26.15): the reply names the port the
        # new instance got, which its page shows. The check opens the form and
        # reads it; it never presses Create, so the answer is a plain 201.
        if p == "/api/instances":
            try:
                new_id = json.loads(body)["id"]
            except (ValueError, KeyError):
                return self.json(400, {"key": "instance-bad-id", "args": [""]})
            return self.json(201, {"id": new_id, "port": 8581})
        # Brief 22 slice 22C1 (22 C.5, the state `model-profiles-new` of
        # check.js): the Models list creates a model profile here, and the bff's
        # reply is 201 with the new id. The check opens the form and reads it; it
        # never presses Create, so the answer is a plain 201.
        if p == "/api/strata/prepare":
            # MP121.17: `name` left the body.
            try:
                named = "name" in json.loads(body or b"{}")
            except (ValueError, TypeError):
                named = True
            if named:
                return self.json(400, {"key": "downloads-malformed", "args": []})
            return self.json(202, {"job": "dl00000009"})
        if p == "/api/profiles/model":
            try:
                doc = json.loads(body)
                new_id = hashlib.sha256(doc["name"].encode("utf-8")).hexdigest()[:8]
            except (ValueError, KeyError, TypeError, AttributeError):
                return self.json(400, {"key": "model-profiles-malformed", "args": []})
            return self.json(201, {"id": new_id})
        # Brief 26 slice IP6b (26.8, fe/briefs/api-contract.md IP4, the state
        # `instance-profile-add` of check.js): the section's add. The body is
        # `{"model"}`, the answer is 201 with the affected answer. The model
        # the pool has not got is the manager's 422 with `field` model, one
        # already listed is its 409. The check opens the form and reads it, and
        # the states list no running instance for `office`, so `running` is
        # empty: the stub starts nothing.
        if p.startswith("/api/profiles/instance/") and p.endswith("/models"):
            pid = unquote(p.split("/")[4])
            row = next((r for r in instance_profiles() if r["id"] == pid), None)
            if row is None:
                return self.json(
                    404, {"key": "no-instance-profile-named", "args": [pid]}
                )
            try:
                sent = json.loads(body)
                model = sent["model"]
            except (ValueError, KeyError, TypeError):
                return self.json(400, {"key": "invalid-request", "args": []})
            # Brief 88 (88.4, 88.14): the add names the Shadow; a body without a
            # name is the bff's 400. The name is the manager's rule: letters,
            # digits, '.', '-' and '_', and no name taken in the profile, ignoring
            # letter case (409 profile-name-taken).
            # A non-text name or model is the bff's malformed 400, never a coerced text.
            if not isinstance(model, str) or ("name" in sent and not isinstance(sent["name"], str)):
                return self.json(400, {"key": "instance-profile-malformed", "args": []})
            taken = profile_models(row) + [x["name"] for x in SHADOWS if x["profile"] == pid]
            # A name not sent is the bff's default: the model's name, then _cp01, _cp02...
            if "name" in sent:
                name = sent["name"].strip()
            else:
                name = model
                n = 0
                while name.lower() in {x.lower() for x in taken}:
                    n += 1
                    name = f"{model}_cp{n:02d}"
            if not re.fullmatch(r"[A-Za-z0-9._-]+", name):
                return self.json(
                    422, {"key": "invalid-model-profile-id", "args": [name], "field": "name"}
                )
            if not any(m["id"] == model for m in MODEL_PROFILES):
                return self.json(
                    422,
                    {"key": "no-model-profile-named", "args": [model], "field": "model"},
                )
            if name.lower() in {x.lower() for x in taken}:
                return self.json(
                    409, {"key": "profile-name-taken", "args": [name], "field": "name"}
                )
            # The copy source is the Shadow the page sends as `fromModel` (88.14).
            source = sent.get("fromModel")
            if source is not None and source not in profile_models(row) and shadow_of(pid, source) is None:
                return self.json(
                    422,
                    {"key": "no-instance-profile-model", "args": [source], "field": "from"},
                )
            new_id = hashlib.sha256(f"{pid}:{name}".encode("utf-8")).hexdigest()[:8]
            SHADOWS.append({"id": new_id, "profile": pid, "model": model, "name": name})
            if model not in row["models"]:
                row["models"].append(model)
            return self.json(201, {"id": new_id, "name": name, "running": [], "notConverged": []})
        # Brief 33 (E2): the connect starts a device flow (202, the flow); the
        # check never presses it.
        if p == "/api/hf/account":
            return self.json(202, hf_account()["flow"] or {"state": "pending", "userCode": "ABCD-EFGH", "verificationUri": "https://huggingface.co/device", "expiresIn": 900, "key": None})
        # Brief 50 (CM7f, section 3): a download start, answered 202 with its job;
        # `dlpost=held` holds it first (see DEFAULTS).
        if p == "/api/downloads":
            if STATE["dlpost"] == "held":
                time.sleep(HOLD_S)
            return self.json(202, {"job": "dl00000001"})
        return self.send_error(404, "no POST of " + p)

    def do_DELETE(self):
        p = urlparse(self.path).path
        # Brief 121 NB8c (MP121.15): the removal of one form. `twoforms=used` answers the
        # manager's refusal for the Strata form, which a Strata Shadow holds; a profile
        # with no form (`off`, `none`) has nothing to remove; `conflict=1` and `dput=409`
        # play the changed-elsewhere refusal as the other writes do.
        if p.startswith("/api/profiles/model/") and p.count("/") == 6 and p.split("/")[5] == "forms":
            engine = unquote(p.split("/")[6])
            if engine not in ("llama.cpp", "strata"):
                return self.json(404, {"key": "unknown-route", "args": []})
            pid = unquote(p.split("/")[4])
            if pid != TWO_FORMS_ID or STATE["twoforms"] in ("off", "none"):
                return self.json(404, {"key": "no-model-profile-named", "args": [pid]})
            if STATE["twoforms"] == "used" and engine == "strata":
                return self.json(409, {"key": "model-profile-assigned", "args": [TWO_FORMS_NAME, "strata-ip"]})
            if STATE["conflict"] == "1" or STATE["dput"] == "409":
                return self.json(409, {"key": "model-profile-changed-elsewhere", "args": []})
            return self.json(200, {"running": [], "notConverged": []})
        # Brief 61: a key's delete, shaped by `gwkeys=`: 204 for a listed key,
        # 404 api-key-unknown for any other id.
        if p.startswith("/api/gateway/keys/") and p.count("/") == 4:
            if STATE["gwkeys"] == "broken":
                return self.json(502, {"key": "api-key-record-invalid", "args": ["Sha256"]})
            kid = unquote(p.split("/")[4])
            if STATE["gwkeys"] != "empty" and kid in {k["id"] for k in GW_KEYS} - GW_KEYS_DELETED:
                GW_KEYS_DELETED.add(kid)
                self.send_response(204)
                self.end_headers()
                return
            return self.json(404, {"key": "api-key-unknown", "args": []})
        # Brief 48, CM7b: a cancel (no query) and a discard (`?discard=1`) of a
        # job answer 204 here.
        if p.startswith("/api/downloads/") and p.count("/") == 3:
            if STATE["discard"] == "unsafe" and "discard=1" in self.path:
                return self.json(422, {"key": "strata-discard-unsafe", "args": []})
            self.send_response(204)
            self.end_headers()
            return
        # Brief 16 slice 17b (17b.8, the state `server-profile-delete` of
        # check.js): a profile's page deletes the file here, and the bff's
        # reply is 204. The check opens the confirm and reads it; it never
        # presses the verb.
        if p.startswith("/api/profiles/server/") and p.count("/") == 4:
            pid = unquote(p.split("/")[4])
            if pid == "default" or pid == LONG_TAG + "x":
                self.send_response(204)
                self.end_headers()
                return
            return self.json(404, {"key": "client-no-server-profile", "args": [pid]})
        # Brief 26 slice IP6b (26.8, fe/briefs/api-contract.md IP4, the state
        # `instance-profile-remove` of check.js): a row's minus removes the
        # entry here. `/api/profiles/instance/<p>/models/<m>` has six slashes,
        # so it is read before the profile's own delete below. The entry the
        # profile does not list is the manager's 404 `no-instance-profile-model`.
        # The check opens the confirm and reads it; it never presses the verb,
        # so the pool stays.
        if (
            p.startswith("/api/profiles/instance/")
            and p.count("/") == 6
            and p.split("/")[5] == "models"
        ):
            pid = unquote(p.split("/")[4])
            model = unquote(p.split("/")[6])
            row = next((r for r in instance_profiles() if r["id"] == pid), None)
            if row is None:
                return self.json(
                    404, {"key": "no-instance-profile-named", "args": [pid]}
                )
            if shadow_of(pid, model) is not None:
                SHADOWS[:] = [x for x in SHADOWS if not (x["profile"] == pid and x["id"] == model)]
                return self.json(200, {"running": [], "notConverged": []})
            if model not in row["models"]:
                return self.json(
                    404, {"key": "no-instance-profile-model", "args": []}
                )
            row["models"].remove(model)
            return self.json(200, {"running": [], "notConverged": []})
        # Brief 26 section 0 (the state `instance-profiles` of check.js): the
        # list page's trash can deletes a profile here, and the bff's reply is
        # 204. The check opens the confirm and reads it; it never presses the
        # verb, so the pool stays. The profile an instance uses refuses with
        # the bff's 409 (brief 26 26.3), as the page shows it.
        if p.startswith("/api/profiles/instance/") and p.count("/") == 4:
            pid = unquote(p.split("/")[4])
            # The bff's refusals are `{key, args}` (fe/briefs/api-contract.md),
            # the body api.ts reads: any other shape is the generic sentence.
            if pid == "default":
                return self.json(
                    409, {"key": "instance-profile-in-use", "args": ["default"]}
                )
            if pid == "coder" and STATE["instuse"] == "race":
                # The state of 26.3's race: the list says no instance runs the
                # profile, and the delete answers that an instance took it.
                return self.json(
                    409, {"key": "instance-profile-in-use", "args": [pid]}
                )
            if pid in [row["id"] for row in INSTANCE_PROFILES]:
                self.send_response(204)
                self.end_headers()
                return
            return self.json(
                404, {"key": "no-instance-profile-named", "args": [pid]}
            )
        # Brief 22 slice 22D (22 D.3, the state `model-profile-delete` of
        # check.js): a model profile's page deletes it here, and the bff's reply
        # is 204. The check opens the confirm and reads it; it never presses the
        # verb, so the profile stays.
        if p.startswith("/api/profiles/model/") and p.count("/") == 4:
            pid = unquote(p.split("/")[4])
            if pid == COPY_SOURCE and STATE["copy"] != "none":
                # Brief 99b: the llama.cpp copy's delete with files (`?files=model`).
                strata_kept = [COPY_NEXT] if STATE["copy"] == "deletedkept" else []
                return self.json(200, {"running": [], "notConverged": [], "removed": [{"path": COPY_MODEL, "size": 38000000000}], "kept": [], "failed": [], "outside": [], "strataKept": strata_kept})
            if pid == MODEL_PROFILE_DOC["id"] and STATE["sharedfile"] == "six":
                return self.json(409, {"key": "model-profile-file-shared", "args": ["/var/lib/llama.cpp/models/qwen4-35b/mmproj-Qwen4.gguf", "a-one", "b-two", "c-three, d", "d-four", "e-five", "f-six"]})
            if pid == MODEL_PROFILE_DOC["id"]:
                self.send_response(204)
                self.end_headers()
                return
            return self.json(404, {"key": "no-model-profile-named", "args": [pid]})
        # Brief 16 slice 17c (17c.7a, the state `instance-remove` of check.js):
        # the instance page removes the record here, and the bff's reply is 204.
        # The check opens the confirm and reads it; it never presses the verb,
        # so the instance stays.
        if p.startswith("/api/instances/") and p.count("/") == 4:
            if unquote(p.split("/")[4]) == "default":
                self.send_response(204)
                self.end_headers()
                return
            return self.json(404, {"key": "client-no-instance", "args": []})
        # Brief 33 (E1): the disconnect answers 200 with revoked true; the
        # check opens its confirm and never presses the verb.
        if p == "/api/hf/account":
            return self.json(200, {"revoked": True})
        # Brief 33 (E2): the cancel of a flow answers 204; the check never
        # presses it.
        if p == "/api/hf/account/flow":
            self.send_response(204)
            self.end_headers()
            return
        return self.send_error(404, "no DELETE of " + p)


# The constructor binds and listens, so the port printed is one a request on it
# reaches; a bind failure (a port in use) exits here with its traceback.
SERVER = ThreadingHTTPServer(("127.0.0.1", PORT), Handler)
print(SERVER.server_address[1], flush=True)
SERVER.serve_forever()
