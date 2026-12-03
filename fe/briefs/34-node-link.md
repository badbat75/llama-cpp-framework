# Brief 34: the node's name is the link to its page (slice NL)

User, 2026-12-03: the content of Node info is reached from the node's name above the instances, and
the entry "Node info" under it goes. The tree reads:

    Nodes
      aorus            (link, #/node)
        instance 1
        instance 2
        instance 3

`#/node`, `GET /api/node` and the page's content do not change, except the heading (NL.6).

## 1. Decisions

1. **One link, no expander.** Today the group does not collapse (20 N.3) and this slice does not make
   it: with one host a fold hides little. When hub mode adds it, the expander is a button of its own
   after the link, in the same row, 24 px or more each way, with `aria-expanded` and `aria-controls` on
   the host's list, never the link itself (a click on the name always opens the page). Not built here.
2. **The link is always there**, so the page never becomes unreachable: "This node" stands for the name
   while the shell's read is pending, after it failed and when the name is missing. It depends on
   `GET /api/version` only for its words, and never on the manager.
3. **The name alone is the link's text**, with no hidden words: the link sits in the list named
   "Nodes", which gives its purpose ([2.4.4](https://www.w3.org/TR/WCAG22/#link-purpose-in-context)),
   the heading it leads to is the same words, and the list of instances takes its name from it.
4. **The page's h1 is the node's name** (preference, recommended): the same words as the link
   pressed, as on an instance's page, and in hub mode two nodes' tabs read apart. "Node info" would leave
   a title no entry of the menu says. The "Host name" row stays (the copied text needs its label).
5. **Icon `computer`** stays on the host. `cpu` had only this use and goes.

## 2. Strings (`en_US.json` and `test/bff.ts`)

| Key | English |
|---|---|
| `nav-node` | deleted |
| `node-title` | deleted (the heading is the host, else `nav-this-node`, unchanged `This node`) |
| `hf-repo-account` | `Hugging Face account on this node's page` |
| `model-profile-hf-repo-hint` | only `connected on Node info;` becomes `connected on this node's page;` |
| `instance-remove-stop-first` | `To remove this instance, stop it first.` (section 4) |
| `instance-remove-question` | `Remove the instance {0}? Its service, name, address and instance tags are removed; its instance profile stays in the list of instance profiles. This cannot be undone.` (section 4) |

## 3. Acceptance criteria

**NL.1 Structure.** The one `li` of `ul[aria-labelledby="nav-nodes"]` holds `a#nav-host` (`href="#/node"`,
no `nav-label` class), then, only when there is an instance to list, `ul[aria-labelledby="nav-host"]`
with one link per instance in the manager's order and nothing else. No `p#nav-host`, no
`button` and no `aria-expanded` in the nav, exactly one link to `#/node` in it.

**NL.2 The link.** Children: `svg.icon` `computer` (`aria-hidden`), then `span.nav-instance` with the
text. Accessible name and visible text: the host name alone (`gpu-box`); the instance list's
accessible name is the same. The element stays the same one when the name lands: its
focus survives the change of words.

**NL.3 Name unknown.** With the version read pending, and after each failure of 13 N.3's
`HOST_FAILURES`, the link reads `nav-this-node`, leads to `#/node` and works. Sign out and sign in as
another user bring the fallback back until that session's read answers.

**NL.4 No instances.** List read pending, failed with no earlier success (a 503 with the manager down
included), or `[]`: `a#nav-host` is there and the `ul[aria-labelledby="nav-host"]` is absent (an empty
list would leave a bare rule). A failed read after a success keeps the links. Removing the last
instance leaves the link.

**NL.5 Current page.** At `#/node` the link has `aria-current="page"`
([WAI-ARIA](https://www.w3.org/TR/wai-aria-1.2/#aria-current)); on every other route it has none, the
instance pages included (their own link is the current one).

**NL.6 The page's title.** At `#/node` the `h1` reads the host name, else `nav-this-node`, the
document title is `page-title` with the same words ([2.4.2](https://www.w3.org/TR/WCAG22/#page-titled)),
and both follow when the name lands, the focus staying on the `h1`. The source is the shell's `host`
(not the name in `GET /api/node`), in the loading, failed and loaded states, so the link and the heading
never differ. The first line of Copy this page is therefore the host name. Nothing else of the page changes.

**NL.7 Keyboard and menu.** Tab order ([2.4.3](https://www.w3.org/TR/WCAG22/#focus-order)): ..., Sign
out, Overview, the node, its instances, Instance profiles, Server profiles, Model profiles, About.
Enter on the node opens the page and focuses its `h1`. Below 960 px a click on it closes the menu, as
any link; Escape is unchanged. The unsaved-changes dialog guards it as any link.

**NL.8 Style.** No new rule, token or class: the link takes `.nav a` (32 px pill, 2.5.8) and its current
and forced-colours rules; `.nav-instance` on the words keeps a 63-character host name without
break points inside the pill at 320 px and at 200 % text (1.4.10, 1.4.4). Deleted:
`.nav-label:has(> .icon)`.

**NL.9 Pointers elsewhere.** The gated-repo line's second link (33 E3) reads the new `hf-repo-account`,
still `#/node` in a new tab; the hint reads its new words. No value in `en_US.json` contains
`Node info`.

**NL.10 Deleted.** The Node info `li` in `NavHost`, `nav-node`, `node-title`, the `cpu` icon (type and
shape in `Icon.tsx`) and its test data, and the comments in `App.tsx`, `NodePage.tsx` and the others that
name the entry (a comment may call the page "the node page").

## 4. Why an instance cannot be removed (one finding, two texts)

Present: every instance is removable, the last one included; Remove is switched off until the
instance is Stopped or Failed, and a line under the run row says why. Placement is right
(beside its control, always visible, the button's description); the words are weak: "Stop it first to
remove it." sits under Start, at the other end of the row from Remove, and names neither the instance
nor the action until its last words. The confirm is also out of date: an instance
no longer owns model profile choices, nor a server profile directly.

**NL.11** `instance-remove-stop-first` has the new text; placement, `aria-describedby` and when it shows
are unchanged (17c.6a), and no disappearing tip ([3.3.2](https://www.w3.org/TR/WCAG22/#labels-or-instructions)).
**NL.12** `instance-remove-question` has the new text; the Confirm in place is unchanged.

Considered and not proposed: a "Stop and remove" single verb (a running instance serves clients:
two deliberate steps are the safeguard), removal from the Overview.

## 5. Earlier lines this replaces

- 13 N.6 and 18 AN.6 (the Node info entry: nav item, icon, Tab order); 18 decision 3 and the title
  and `h1` words of 18 AN.5 (NL.6); `nav-node` and `node-title` of 18 section 2.
- 20: decision 3's list (the host is now the link), decision 7 (`cpu`), N.3 item 2, N.4 (text, no link,
  no Tab stop: now NL.1 to NL.3), N.6 (NL.4), N.7 (all), N.10's order (NL.7), N.11's host-label rule.
  20 decisions 2 and 4 and N.12 stand; N.9 stands (About alone in its list).
- 16 17c.7's "the host label and Node info stay" (now the node link), and the Tab orders of 16 that name
  Node info; 16 17c's two texts. 17 U17f.4's first copied line. 33: "on Node info" in the two texts.

## 6. Tests and files that change

Nav order lists: `App`, `ModelProfiles`, `ModelProfilesFilter`, `ModelProfileContent`, `ProfilesNav`,
`HearthNav`, `NodeNav`, `NodesMenu1`, `NodesMenu2` (20 N.4, N.6, N.7, N.11), `HearthIcons` (`computer`
is now in a link, `cpu` goes), `ServerProfiles1`, `InstanceProfiles1`, `InstancePage`,
`HearthTilesBoot` (check). Title: `NodePage`, `NodeNav`, `NodesMenu2`, `HfAccount33`, `CopyFacts17f`,
`NodeMemory24`, `U17aSkeletons`. Texts: `Instances17c`, `ModelSource22E` (through `en()`). UX check: the
`#/node` states wait for the `h1` by `HOST`; `NAV_HOST` is absent in a state with no instance.
Code: `App.tsx`, `NodePage.tsx` (takes `host`), `Icon.tsx`, `index.css`, `en_US.json`. A query by a
host-name link or heading may now match twice (nav, Overview `h2`): scope it to the nav or `main`.

Review: shots at 1280 and 320 px, light, dark, forced colours, 200 %, with and without instances; the
host's icon is one indent left of the instances' icons, its pill the same height as theirs.

## 7. Out of scope

Collapsing, hub mode, `#/nodes/<node>`, links from the Overview's host heading, the page's content. The
docs agent updates `crates/bff/README.md` (nav and `#/node` row) and `AGENTS.md`.
