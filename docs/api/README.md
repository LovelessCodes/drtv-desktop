# The API, as a schema

`openapi.yaml` describes what `dr.dk/drtv` actually answers — every route this app calls, with the
parameters that turn out to matter and the payload shapes as they arrive. It is **unofficial**:
DR publishes no schema, so this one was written from the wire, and it is documentation of someone
else's service rather than a contract with it. DR can change any of it tomorrow.

## Reading it

Any OpenAPI viewer will do. This directory carries a Scalar page that loads the schema beside it:

```sh
python3 -m http.server -d docs/api 8080     # then open http://localhost:8080/
```

Or let Scalar serve the file itself, with no page needed:

```sh
npx @scalar/cli document serve docs/api/openapi.yaml
```

On scalar.com, import the schema by URL — it is published at
<https://sandbox.scalar.com/files/nVNSk/openapi.yaml>. Treat that sandbox as a snapshot: the file in
this repository is the source, and re-sharing replaces the copy.

## Keeping it honest

```sh
npx @scalar/cli document validate docs/api/openapi.yaml    # spec conformance
npx @scalar/cli document lint docs/api/openapi.yaml        # Spectral, mostly example warnings
```

Both pass today, apart from the linter's reminders that most schema properties carry no example —
DR's own payloads are the examples, and inventing plausible ones for a service that is not ours
would be the wrong kind of tidy.
