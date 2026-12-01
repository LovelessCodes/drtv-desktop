# How DR's own television client asks

Notes on the installed LG app (`dk.dr.drtv.webos2`), because every parameter this app sends came from
it and every future question of the shape "does DR have something we are not asking for?" should
start here rather than from a guess.

**Unofficial.** No DR code is included in this repository; this is a description of public HTTP
behaviour, recorded so the next change can be checked against it.

## The package on the television is a stub

`/media/cryptofs/apps/usr/palm/applications/dk.dr.drtv.webos2/` holds about 120 kB: icons,
`webOSTVjs`, an `appinfo.json` declaring `subType: hbbtv`, and a 1 kB `index.html` that begins with
`NCGFILE_HEADER`. That file is NCG-protected (per-`cid` content key, Diffie-Hellman session key,
licences from LG's app-DRM service — `libncg_agent.so` and `data/appdrm/.ncg_{cid,sid}.sys` on the
device) and it is not the application: it is a redirect.

A decrypted `index.html` can be read out of the WebAppMgr renderer's memory while the app runs, which
is how the request shape was originally found — but **it is not necessary**, and it costs a launch on
a television somebody may be watching.

## The application is public

```
https://hbbtv.dr-massive.com/                     red-button launcher (HbbTV 1.1.1 XHTML)
  └ /jumppage/index.html                          loads ./js/app.js
      └ /drtv/index.html?apptype=v2                the real app; names its bundles
          ├ /drtv/runtime.<hash>.js
          ├ /drtv/vendors.<hash>.js
          └ /drtv/app.<hash>.js                    ~605 kB, minified, unobfuscated
```

The bundle names every endpoint it uses, as swagger-style templates. The ones this app speaks:

| path | notes |
|---|---|
| `/page` | the front page: ordered `entries`, each naming a `list` or carrying `items` |
| `/lists` | `ids=<id>\|page_size=<n>,…` — several lists in one reply |
| `/lists/{id}` | one list, paged |
| `/recommendations/{id}` | **a personal row** — see below |
| `/items/{id}` | `expand=children` for a show's seasons and a season's episodes |
| `/items/{id}/videos` | the renditions, with `accessService` and `drm` |
| `/v2/search` | named groups, not a flat item list |
| `/account/profile/{watched,bookmarks,continue-watching}` | the profile's own lists |

Base URLs: the bundle's swagger default is `test95-webfacing.dr-massive.com:8002`, its `curEnv`
fallback is `https://api.drtv-platform.dr.dk/api`, and the television API this app actually uses is
`https://prod95.dr-massive.com/api` (`device=hbbtv`). Streams are fetched with
`device=tv_lg_webos` — a different value, and load-bearing.

## The personal row

*Mest sete lige nu* — "most watched right now" — is not a list an editor filled. The page ships it as

```json
{"type": "RecommendationEntry", "title": "Mest sete lige nu",
 "list": {"id": "486316", "size": 12, "items": []}}
```

and on the web page as a plain `ListEntry` whose list carries
`customFields.UsecaseId = "DRTV/production/FL_7/Forside/Mest_sete"`. The client retypes the second
spelling to the first, then asks:

```
GET /recommendations/486316?device=hbbtv&distributor=primary&ff=idp,ldp,rpt,sv2,dpl,cd
    &geoLocation=dk&isDeviceAbroad=false&isLive2VodSupported=false&lang=da&segments=drtv
    &sub=Registered&item_limit=100
Authorization: Bearer <profile token>
```

Measured on 2026-11-29:

- `/lists?ids=486316` answers `size: 0` and no items — which is why this row was invisible to an
  earlier version of this app, and why it was wrongly blamed on the account's `optedout` segment.
- `/recommendations/486316` answers **35 titles** (`size: 35`). `item_limit` above 35 changes nothing;
  `item_limit=200` is refused with a 400; `sub` may be `Registered` or `Anonymous`.
- Without the profile token the answer is **401**, so a signed-out viewer has no such row. The app
  asks anyway and drops the row when the answer is empty, exactly as it treats the profile's own
  lists.
- `content_id` (the anchor item a personalised row can be computed against) is omitted on the front
  page, where there is no anchor — the client does the same.

The row's items are ordinary `show` and `program` objects, so they need no special handling once
they arrive: `fill_lists` matches them by list id like any other reply.

### The web edition's computed rows need a web token, and this app has a television one

Measured on 2026-11-30, on the web page's own rows (`Mest sete lige nu`, `Nye programmer`,
`Populære dokumentarer`, `Nye og populære serier`, `Fordi du så:`, `Fordi du tilføjede`,
`Vi tror, du kan lide`, `Der er episoder du ikke har set`):

- `/lists?ids=<the UUID>` answers **200 with `size: 0` and no items** — an empty list, not an error.
  This is the same silent nothing the television service gives for its own `486316`.
- `/recommendations/<the UUID>` on `api.drtv-platform.dr.dk` answers **401
  `Access Token Required` anonymously**, and **401 `IDX10517: Signature validation failed. The
  token's kid is missing`** with this app's profile token.
- `/recommendations/<the UUID>` on `prod95.dr-massive.com` answers **404
  `List with id '…' was not found`** — the television service has never heard of the web's UUIDs.

The two services sit behind **two different key sets**: a token DR issued for one is not merely
unauthorised on the other, it fails signature validation. A desktop viewer signed in through the
television client therefore cannot read the web edition's computed rows at all, and no parameter
makes `/lists` compute them.

**What the app does.** A row that comes back empty is filled from the television edition's row of
the same name (`card::empty_namesakes`, matched on the row's title and re-fetched through the
endpoint that owns that list's kind), because the catalogue is one and DR's vocabulary is shared:
*Nye programmer* is a row on both editions. A row with no namesake — `Fordi du så:`, *Vi tror, du
kan lide* — is **left out**, not drawn as a heading with nothing under it, and the count is written
to the log.

**The composition moves within a day.** Two scrapes ninety minutes apart on 2026-11-30 named
`Nye programmer` differently: first as an algorithmic row (`c8da509b-…`, `UsecaseId
DRTV/production/FL_7/Forside/NP-A`, `size: 0`), then as an editorial list with 41 inlined items. So
a row that works today may be one the app must rescue tomorrow, and vice versa — the two paths have
to exist together rather than one replacing the other.

**And it moves under the viewer's own feet.** At 12:33 the same page named a `ContinueWatching`
entry, at 12:40 and 12:43 it named none (six consecutive fetches agreed), and at 12:49 it named one
again. So `Se videre` — the profile's half-watched programmes, not an editor's shelf — is one row
the CMS does not get to schedule: when the edition leaves it out the app asks
`/account/profile/continue-watching/list` itself and inserts the row under the band, exactly where
DR's own clients put it, and says so in the log. A viewer with nothing half-watched is given no
empty heading.

## Two front pages, and one row name over two lists

DR publishes the front page twice, editorially, per device. Measured on Monday 2026-11-30:

| row | television product (`prod95.dr-massive.com`, `device=hbbtv`) | web product (`api.drtv-platform.dr.dk`, `device=web`) |
| --- | --- | --- |
| first band | list `148046`, `/liste/drtv-hero-monday-0600_148046`, 12 items, first *SoMe-krigerne på Borgen* | list `4b82d861-a541-87be-b1db-7e7635b09ae6`, `/liste/drtv-hero-monday-0600-xmi9k`, 12 items, first *8 stadier til et drab* |
| *Nye programmer* | list `559086`, `/liste/np-a_559086`, 42 items, first *Den, der slap væk* | list `cda0b411-469a-874e-ab43-940dbca01597`, `/liste/nye-programmer-xf0na`, 41 items, first *Stor Mand - Sandheder fra barbershoppen* |
| *Populære dokumentarer* | list `273805`, 134 items | list `0d29d1d8-5cbf-8fb2-a0d4-92aa3ad239f2`, 139 items |
| the page | 19 entries | 37 entries in the rendered page; `/page?sub=Registered` returns 9, and *Nye programmer* is not among them |

The band carries the same name on both sides — `drtv-hero-monday-0600`, DR's scheduled hero for
Monday 06:00 — which is how to tell that neither copy is stale: they are two editorial editions of one
slot, not one list served to two devices. Every named row behaves the same way, so a row this app
draws and a row dr.dk draws can differ in both order and membership while both are correct.

The catalogue itself is shared. `8 stadier til et drab` and `Stor Mand` are absent from the television
product's *Nye programmer* but present on this side: `/v2/search` finds them as `633648` and `631637`,
and every web item's `path` ends in the numeric id the television API accepts
(`/program/8-stadier-til-et-drab_633648`, `/serie/stor-mand-_-sandheder-fra-barbershoppen_631637`).

Editorial web rows answer **anonymously** (`/lists?ids=<uuid>` at `device=web`); the web base does
**not** answer `Bookmarks` or `ContinueWatching` without a web session, so a viewer's own rows can
only come from the television product. The site's 37-row order is not served by any JSON endpoint —
it exists only in the markup of `https://www.dr.dk/drtv`.

`8 stadier til et drab` is `availability: "ComingSoon"`: `/items/633648/videos` answers 400 on both
`device=hbbtv` and `device=tv_lg_webos`. The first slide of dr.dk's band is a promo with no file
behind it, which is why a hero slide must offer *Se mere* and not only *Afspil*.

## Which front page this app draws, and where the base URLs come from

The app draws the **web** edition — dr.dk/drtv's — and falls back to the television composition only
if the site's markup can no longer be read, which it says in the log rather than hiding.

Nothing negotiates between the two editions. There is no discovery call, no capability probe, no
redirect: each client is *built* around one base URL.

- the site's markup carries `env.CLIENT_SERVICE_URL='https://api.drtv-platform.dr.dk/api'` (with
  `CLIENT_SERVICE_CDN_URL` the same) and `CLIENT_SERVER_ENV='prod'`;
- the HbbTV bundle carries `curEnv` and `https://prod95.dr-massive.com/api`;
- the site's page names `drtv-platform` 378 times and never `dr-massive`, `curEnv`, `apiBase`,
  `swagger` or `discover`.

One service, two editorial editions keyed by `device`. Routes, shapes and ids for the shared catalogue
are identical — the same item is `633648` on both — while list ids are per edition: numeric on the
television product (`559086`), UUIDs on the web one (`cda0b411-469a-874e-ab43-940dbca01597`).

That leaves one thing that cannot be fetched as JSON: **the site's order of rows**. `/page?sub=Registered`
answers nine entries on the web base, none of them *Nye programmer*, while the rendered page carries
thirty-nine. So `drtv-api`'s `web` module reads the entry array out of the page's own markup
(`crates/drtv-api/src/web.rs`), fetches each editorial row anonymously by its UUID, and rewrites every
item's id to the numeric one its `path` ends in, because every other call in this client — detail,
seasons, videos — goes to the television service where the catalogue lives under numeric ids.

Two properties of the web payload the reader has to survive: it emits `null` where the television
service omits a key (serde's `default` covers absence, not null — so nulls are stripped before
parsing), and its hero entry is titled `header : DRH6 : entry-0`, a CMS template name — so the hero
has to be identified by something other than "the entry has no title".

**And the thing that identifies it moves.** Three marks have been seen, and a reader has to accept
all of them (measured 2026-11-30 and 2026-12-01):

| mark | where | example |
| --- | --- | --- |
| `list.customFields.PathIdSegment` | television edition, and the site until 2026-11-30 | `drtv-hero-monday-0600_148046` |
| `list.path` | the site from 2026-12-01, which stopped setting `PathIdSegment` on the band | `/liste/hero-tirsdag-xns2t` |
| `customFields.autoCycle`, on the **entry** | the site, both days | `8` — the seconds DR holds each slide |

`autoCycle` is the one that cannot be anything but a band: it is a dwell time, and every other entry
on the page either is a strip of buttons or a list of tiles that nobody rotates. Match it as a whole
word — `hero` inside `heroiske` is a heading about heroic women, and `top-text-links--jul-_2__628181`
is the strip of links, not the band.

## Artwork is resized to fit, not to crop — and never asked by URL alone

Every picture is a `ResizeImage` call with `Width=` and `Height=` in the query, and DR's handler
**fits the picture inside the box it is given and pads the rest**. Ask a 960×540 still for
`Width=2880&Height=800` and the answer is a genuine 2880×800 PNG: 1.4 MB of 16:9 photograph
letterboxed in black, with the bars baked in. Drawn across a detail page's band, that is a backdrop
which stops two thirds of the way across the window.

So the request is the picture's own aspect scaled to the box's width — `960×540` at 2880 becomes
`2880×1620` — and the surplus is cropped where it is painted (`cover_uv`). `card::declared_size`
reads the pair out of the URL, and `card::cover_pixels` does the scale; the pair is only a *default*
of 16:9 when the URL declares nothing, which is what a still and a `tile` are.

And **a URL is an address, not a size.** `ImageCache` keys a texture by its address *and* the pixels
it asked for, because the same photograph is legitimately two textures: the hero band draws its slide
at 1920×1080 and the twelve cards along the band's bottom draw the same addresses at 234×132. Keyed by
URL alone, whichever asked first decided how sharp every slide would be — and the cards, painted after
the first slide in the same frame, always won, so every slide but the one already on screen arrived as
a thumbnail stretched across the band.
