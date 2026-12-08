fmt:
    cargo +nightly fmt

publish-rorm-declarations:
    cargo publish --package rorm-declaration

publish-rorm-sql:
    cargo publish --package rorm-sql -F postgres-only --dry-run
    cargo publish --package rorm-sql -F sqlite -F postgres

publish-rorm-db:
    cargo publish --package rorm-db -F postgres-only --dry-run
    cargo publish --package rorm-db -F all-drivers

publish-rorm-cli:
    cargo publish --package rorm-cli

publish-rorm:
    cargo publish --package rorm --no-default-features -F postgres-only --dry-run
    cargo publish --package rorm -F all-drivers

publish-rorm-macro-impl:
    cargo publish --package rorm-macro-impl

publish-rorm-macro:
    cargo publish --package rorm-macro
