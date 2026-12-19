# BDN — Base de Datos numérica

Prototipo en Rust (biblioteca + CLI) de un almacén vectorial **rápido, ligero, opaco para humanos y controlado por IA**.

No hay servidor web: solo `libbdn` y el binario `bdn`.

## Qué hace

- **Tramas COBS** con `0x00` como delimitador exclusivo en disco.
- **Vectores `int8`** más `scale`/`norm` para búsqueda top-k por coseno.
- **Payloads opacos** (bytes o tokens `u32`) cifrados en reposo con ChaCha20-Poly1305.
- **Log append-only** mapeado con `mmap`, más `compact`.
- **DSL numérico** de opcodes terminado en `0`, en modo texto y en modo binario.

La especificación completa, incluido cómo `0` deja de ser ambiguo, está en [SPEC.md](SPEC.md).

## Cómo `0` no se confunde con los datos

Hay dos cables distintos:

1. **Disco y DSL binario.** Cada trama se pasa por COBS, que garantiza que el interior **nunca** contiene el byte `0x00`. Ese byte se escribe solo *entre* tramas. Un `i8` igual a 0 o un `u32` con bytes nulos viven dentro de la trama decodificada; en el cable COBS ya no son `0x00`.
2. **DSL texto-numérico.** El token decimal `0` **termina** la instrucción. Ningún argumento puede ser `0`. Los campos que ya son `>= 1` (`opcode`, `col_id`, `dim`, `k`) se escriben en crudo, de modo que el alta canónica es `1 1 128 0`. Los campos que sí pueden ser cero o negativos se desplazan: `rec_id+1`, componente `i8 + 129`, `payload_len+1`, palabra `u32+1`, peso `zigzag+1`.

Un `0` en mitad de un comando texto no es un dato: cierra la instrucción.

## Compilar y probar

```bash
cargo test
cargo run --release -- bench
```

## CLI

```bash
cargo run -- create data.bdn
cargo run -- exec data.bdn "1 1 128 0"
cargo run -- exec data.bdn          # lee el DSL texto por stdin
cargo run -- exec data.bdn --binary # lee tramas COBS por stdin
cargo run -- compact data.bdn
cargo run -- stats data.bdn
cargo run -- repl data.bdn
cargo run --release -- bench
```

La clave del motor se crea sola en `data.bdn.key`. El archivo `data.bdn` solo contiene tramas COBS y delimitadores `0x00`.

## Arquitectura

```
CLI / DSL  →  Engine  →  log COBS mmap  (*.bdn)
                 │              │
                 │              └─ payloads ChaCha20-Poly1305
                 ├─ índice vivo en RAM (id → vector i8 + scale/norm + offset)
                 └─ búsqueda top-k: producto punto i8 → i32 (AVX2 si hay)
```

Módulos:

| Módulo | Responsabilidad |
| --- | --- |
| `cobs` | Codificar/decodificar tramas sin `0x00` interior |
| `storage` | Append, `mmap`, reescritura de compactación |
| `crypto` | Clave del motor y AEAD de payloads |
| `quant` / `search` | int8, coseno, top-k |
| `record` | Codec binario de registros |
| `dsl` | Parser/ejecutor texto y binario |
| `engine` | Colecciones, replay, compactación |

Dependencias: `memmap2`, `chacha20poly1305`, `rand`.

## DSL mínimo

```
1 <col> <dim> 0
2 <col> <rec+1> <vector_i8_offset...> <payload_len+1> <payload_u32+1...> 0
3 <col> <rec+1> <vector_i8_offset...> <payload_len+1> <payload_u32+1...> 0
4 <col> <rec+1> 0
5 <col> <k> <query_i8_offset...> 0
6 <col> <a+1> <b+1> <weight_zigzag+1> 0
7 <col> 0
8 <col> <rec+1> 0
9 <col> <rec+1> 0
```

`9` lee el payload (extensión del prototipo para poder recuperar lo insertado).

## Benchmark de referencia

Medido con `cargo run --release -- bench` en esta máquina (búsqueda top-10, 64 consultas, vectores unitarios aleatorios):

| n | dim | inserciones/s | búsqueda p50 | tamaño en disco |
| ---: | ---: | ---: | ---: | ---: |
| 10 000 | 128 | 366 760 | 154.8 µs | 1 850 016 B |
| 100 000 | 128 | 372 511 | 2 040.7 µs | 18 500 016 B |
| 10 000 | 384 | 248 701 | 369.9 µs | 4 415 704 B |
| 100 000 | 384 | 235 088 | 4 738.9 µs | 44 156 823 B |

Los números incluyen cifrado de payload y escritura append-only. La búsqueda es fuerza bruta sobre los vectores `i8` vivos.
