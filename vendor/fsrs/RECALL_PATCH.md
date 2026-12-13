# Recall's FSRS patch

Source is the crates.io FSRS 6.6.2 release, upstream revision
`6088949b99d44f46f5328fd7289d209b9a842b68`. See [LICENSE](LICENSE).

Recall uses portable libm for the scalar scheduler's logarithm, exponential,
and power operations. The upstream calls can delegate to different math
implementations on the server and in WebAssembly. The patch keeps the model,
parameters, and optimizer from the pinned upstream release. This package is
excluded from Recall's workspace test targets. The Recall parity suite compares
the compiled native and browser scheduling paths directly.
