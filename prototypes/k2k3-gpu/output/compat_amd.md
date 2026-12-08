# Kompatibilität amd

| Backend | Typ | Szene | Status | anderes n | davon stabil | \|Δμ\| p99 | GPU-Zeit | Wandzeit |
|---|---|---|---|---:|---:|---:|---:|---:|

GPU: AMD Radeon(TM) Graphics | Backend: Vulkan | Treiber: AMD proprietary driver 26.5.2 (AMD proprietary shader compiler) | wgpu 30.0.2 | SHADER_F64: true | Zeitstempel: true (Periode 10.000 ns) | fma fused: true

| vulkan | f32 | s1e12 160×90 | läuft | 9.96 % | 0 | 1.8e2 | 2.6 ms | (0.3 s für alle Typen dieser Szene) |
| vulkan | f32r | s1e12 160×90 | läuft | 9.96 % | 0 | 1.8e2 | 5.2 ms | (0.3 s für alle Typen dieser Szene) |
| vulkan | fexp | s1e12 160×90 | läuft | 9.96 % | 0 | 1.8e2 | 6.8 ms | (0.3 s für alle Typen dieser Szene) |
| vulkan | dfexp | s1e12 160×90 | läuft | 0.34 % | 0 | 8.6e-4 | 16.5 ms | (0.3 s für alle Typen dieser Szene) |
| vulkan | f64 | s1e12 160×90 | läuft | 0.14 % | 0 | 3.6e-5 | 11.6 ms | (0.3 s für alle Typen dieser Szene) |
| vulkan | fexp+bla | s1e12 160×90 | läuft | 9.76 % | 0 | 1.8e2 | 8.1 ms | (0.3 s für alle Typen dieser Szene) |
| vulkan | f32 | m4e40 160×90 | Pixelabstand 2^-139 unter dem Bereich von f32 | – | – | 0.0e0 | 0.0 ms | (2.2 s für alle Typen dieser Szene) |
| vulkan | f32r | m4e40 160×90 | läuft | 33.98 % | 2 | 3.8e2 | 164.2 ms | (2.2 s für alle Typen dieser Szene) |
| vulkan | fexp | m4e40 160×90 | läuft | 33.98 % | 2 | 3.8e2 | 175.1 ms | (2.2 s für alle Typen dieser Szene) |
| vulkan | dfexp | m4e40 160×90 | läuft | 1.10 % | 0 | 5.4e-1 | 361.5 ms | (2.2 s für alle Typen dieser Szene) |
| vulkan | f64 | m4e40 160×90 | läuft | 0.59 % | 0 | 2.9e-2 | 264.2 ms | (2.2 s für alle Typen dieser Szene) |
| vulkan | fexp+bla | m4e40 160×90 | läuft | 16.45 % | 0 | 2.6e2 | 19.4 ms | (2.2 s für alle Typen dieser Szene) |
| vulkan | f32 | m2e333 96×54 | Pixelabstand 2^-1111 unter dem Bereich von f32 | – | – | 0.0e0 | 0.0 ms | (17.5 s für alle Typen dieser Szene) |
| vulkan | f32r | m2e333 96×54 | läuft | 90.62 % | 21 | 2.0e3 | 3439.2 ms | (17.5 s für alle Typen dieser Szene) |
| vulkan | fexp | m2e333 96×54 | läuft | 90.62 % | 21 | 2.0e3 | 3536.5 ms | (17.5 s für alle Typen dieser Szene) |
| vulkan | dfexp | m2e333 96×54 | läuft | 2.95 % | 0 | 5.9e1 | 6946.4 ms | (17.5 s für alle Typen dieser Szene) |
| vulkan | f64 | m2e333 96×54 | Pixelabstand 2^-1111 unter dem Bereich von f64 | – | – | 0.0e0 | 0.0 ms | (17.5 s für alle Typen dieser Szene) |
| vulkan | fexp+bla | m2e333 96×54 | läuft | 29.48 % | 0 | 3.7e2 | 15.4 ms | (17.5 s für alle Typen dieser Szene) |

GPU: AMD Radeon(TM) Graphics | Backend: Dx12 | Treiber: 31.0.21925.1001  | wgpu 30.0.2 | SHADER_F64: false | Zeitstempel: true (Periode 10.000 ns) | fma fused: false

| dx12 | f32 | s1e12 160×90 | läuft | 9.96 % | 0 | 1.8e2 | 2.9 ms | (0.8 s für alle Typen dieser Szene) |
| dx12 | f32r | s1e12 160×90 | läuft | 9.96 % | 0 | 1.8e2 | 7.2 ms | (0.8 s für alle Typen dieser Szene) |
| dx12 | fexp | s1e12 160×90 | läuft | 9.96 % | 0 | 1.8e2 | 8.4 ms | (0.8 s für alle Typen dieser Szene) |
| dx12 | dfexp | s1e12 160×90 | läuft | 0.34 % | 0 | 8.6e-4 | 17.5 ms | (0.8 s für alle Typen dieser Szene) |
| dx12 | f64 | s1e12 160×90 | SHADER_F64 fehlt | – | – | 0.0e0 | 0.0 ms | (0.8 s für alle Typen dieser Szene) |
| dx12 | fexp+bla | s1e12 160×90 | läuft | 9.76 % | 0 | 1.8e2 | 9.4 ms | (0.8 s für alle Typen dieser Szene) |
| dx12 | f32 | m4e40 160×90 | Pixelabstand 2^-139 unter dem Bereich von f32 | – | – | 0.0e0 | 0.0 ms | (1.9 s für alle Typen dieser Szene) |
| dx12 | f32r | m4e40 160×90 | läuft | 33.98 % | 2 | 3.8e2 | 199.0 ms | (1.9 s für alle Typen dieser Szene) |
| dx12 | fexp | m4e40 160×90 | läuft | 33.98 % | 2 | 3.8e2 | 198.2 ms | (1.9 s für alle Typen dieser Szene) |
| dx12 | dfexp | m4e40 160×90 | läuft | 1.10 % | 0 | 5.4e-1 | 399.5 ms | (1.9 s für alle Typen dieser Szene) |
| dx12 | f64 | m4e40 160×90 | SHADER_F64 fehlt | – | – | 0.0e0 | 0.0 ms | (1.9 s für alle Typen dieser Szene) |
| dx12 | fexp+bla | m4e40 160×90 | läuft | 16.45 % | 0 | 2.6e2 | 22.0 ms | (1.9 s für alle Typen dieser Szene) |
| dx12 | f32 | m2e333 96×54 | Pixelabstand 2^-1111 unter dem Bereich von f32 | – | – | 0.0e0 | 0.0 ms | (19.2 s für alle Typen dieser Szene) |
| dx12 | f32r | m2e333 96×54 | läuft | 90.62 % | 21 | 2.0e3 | 3905.9 ms | (19.2 s für alle Typen dieser Szene) |
| dx12 | fexp | m2e333 96×54 | läuft | 90.62 % | 21 | 2.0e3 | 4005.7 ms | (19.2 s für alle Typen dieser Szene) |
| dx12 | dfexp | m2e333 96×54 | läuft | 2.95 % | 0 | 5.9e1 | 7719.8 ms | (19.2 s für alle Typen dieser Szene) |
| dx12 | f64 | m2e333 96×54 | Pixelabstand 2^-1111 unter dem Bereich von f64 | – | – | 0.0e0 | 0.0 ms | (19.2 s für alle Typen dieser Szene) |
| dx12 | fexp+bla | m2e333 96×54 | läuft | 29.48 % | 0 | 3.7e2 | 15.4 ms | (19.2 s für alle Typen dieser Szene) |
