# GPU-BLA (fexp+bla) nvidia-vulkan (Stand 2026-12-03)

| Szene | Zoom | Bild | ε | Tabelle | GPU-Zeit | Wand | Submits | Mrd. It/s (logisch) | Sprünge/Pixel | anderes n | fein / grob / **stabil** | \|Δμ\| p50 / p99 | CPU-Wahrheit (k5, 8 Threads) |
|---|---|---|---|---|---:|---:|---:|---:|---:|---:|---:|---:|---|
| s1e12 | 1e12 | 800×450 | 2^-24 | 10 Ebenen, 990 Einträge, 0.0 MiB, Aufbau 0 ms | **28 ms** | 32 ms | 8 | 26.5 | 108 | 9.68 % | 29894 / 4947 / **20** | 1.3e-4 / 1.9e2 | plain 0.00 s |
| m1e30 | 1e30 | 800×450 | 2^-24 | 12 Ebenen, 3081 Einträge, 0.1 MiB, Aufbau 0 ms | **39 ms** | 41 ms | 10 | 138.0 | 147 | 13.31 % | 47324 / 606 / **3** | 4.0e-4 / 2.3e2 | plain 0.00 s |
