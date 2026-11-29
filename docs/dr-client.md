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
