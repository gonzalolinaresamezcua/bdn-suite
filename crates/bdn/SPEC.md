# Especificación BDN (Base de Datos numérica)

BDN es un almacén vectorial append-only, opaco para humanos y controlable por un agente mediante un DSL numérico. El byte `0x00` es el único delimitador en disco y en el modo binario del DSL.

## 1. El papel de `0`

`0` tiene dos significados, según el modo. Nunca es a la vez dato y terminador.

### 1.1 Disco y DSL binario: COBS + delimitador `0x00`

Cada registro (y cada instrucción binaria) se codifica con **COBS** (Consistent Overhead Byte Stuffing). La salida COBS **nunca contiene el byte `0x00`**. Ese byte se escribe **solo** detrás de cada trama:

```
COBS(trama_1) 00 COBS(trama_2) 00 ... COBS(trama_n) 00
```

Dentro de una trama decodificada sí pueden aparecer ceros (un `i8` igual a 0, un `u32` little-endian con bytes nulos, un payload cifrado, etc.). COBS los sustituye por códigos de distancia, así que el escáner de disco puede partir el archivo buscando `0x00` sin ambigüedad.

El archivo debe terminar en `0x00`. No se permiten tramas vacías ni delimitadores consecutivos.

### 1.2 DSL texto-numérico: el token `0` termina la instrucción

El modo texto es una secuencia de enteros decimales sin signo separados por espacios. El token **`0` cierra la instrucción** y no puede aparecer como argumento. Por eso todo argumento se emite como un entero `>= 1`.

Campos que el motor exige ya `>= 1` se escriben en crudo:

| Campo | En el cable | Ejemplo |
| --- | --- | --- |
| opcode | `1..9` | `1` |
| `col_id` | crudo, `>= 1` | colección 1 → `1` |
| `dim` | crudo, `>= 1` | dim 128 → `128` |
| `k` | crudo, `>= 1` | top-10 → `10` |

Así, el ejemplo canónico de alta de colección es exactamente:

```
1 1 128 0
```

Campos que pueden valer `0` o ser negativos se desplazan u ofuscan:

| Campo | Codificación texto | Rango del token |
| --- | --- | --- |
| `rec_id` (`u32`) | `rec_id + 1` | `1 .. 2^32` |
| componente `i8` | `valor + 129` | `1 .. 256` (`-128 → 1`, `0 → 129`, `127 → 256`) |
| `payload_len` (nº de `u32`) | `len + 1` | payload vacío → `1` |
| palabra de payload `u32` | `valor + 1` | `0 → 1` |
| peso de enlace `i32` | `zigzag(peso) + 1` | `0 → 1`, `-1 → 2`, `1 → 3` |
| recuento de hits / enlaces | `n + 1` | cero hits → `1` |
| puntuación | `zigzag(round(score * 1e6)) + 1` | coseno en `[-1, 1]` |

`zigzag(n) = (n << 1) XOR (n >> 31)` sobre `i32`.

Un `0` en medio de una instrucción texto **no** es un dato: corta el comando y deja tokens sobrantes, que el parser rechaza. No hay ambigüedad.

### 1.3 Resumen

| Modo | Qué significa `0` | Cómo viajan los ceros de los datos |
| --- | --- | --- |
| Disco | delimitador de trama `0x00` | COBS |
| DSL binario | delimitador de instrucción `0x00` | COBS; el interior es little-endian crudo |
| DSL texto | token terminador | offset / zigzag; ningún argumento vale `0` |

## 2. Formato en disco

Archivo `*.bdn`, log append-only mapeado con `mmap`.

1. Primera trama: cabecera `0x10 || BD DB 01 01` (magia numérica, sin texto).
2. Resto: registros de operación.

Todos los enteros van en little-endian. Tras decodificar COBS:

### Cabecera (`0x10`)

```
u8  op = 0x10
u8  magic[4] = {0xBD, 0xDB, 0x01, 0x01}
```

### Crear colección (opcode 1)

```
u8 op=1 | u32 col | u16 dim
```

### Insertar / actualizar (opcodes 2 y 3)

```
u8  op
u32 col
u32 rec
u16 dim
i8  q[dim]          // vector cuantizado
f32 scale
f32 norm
u32 ct_len          // nonce no incluido; incluye tag Poly1305 (16 B)
u8  nonce[12]
u8  ciphertext[ct_len]
```

El payload en claro **nunca** se escribe. Se cifra con ChaCha20-Poly1305 y una clave de 32 bytes gestionada por el motor, guardada en el fichero lateral `*.bdn.key`.

### Borrar (opcode 4)

```
u8 op=4 | u32 col | u32 rec
```

Tumba lógica. La compactación elimina el registro y sus tumbas.

### Enlace (opcode 6)

```
u8 op=6 | u32 col | u32 a | u32 b | i32 weight
```

El enlace es no dirigido en el índice en memoria.

La compactación reescribe el log solo con cabecera, colecciones, registros vivos y enlaces vivos, y sustituye el archivo de forma atómica.

## 3. Cuantización y búsqueda

- La API de biblioteca acepta `f32` y cuantiza a `i8` simétrico: `scale = max(|v_i|) / 127`, `q_i = round(v_i / scale)` recortado a `[-127, 127]`. Se guarda también la norma L2 original.
- El DSL inserta componentes `i8` ya cuantizados (`scale = 1`, norma L2 del vector `i8`).
- Top-k: producto punto `i8` acumulado en `i32` (bucle auto-vectorizable; ruta AVX2 si está disponible), luego coseno `dot * scale_q * scale_d / (norm_q * norm_d)`.

Los vectores `i8` vivos se cachean en RAM para la búsqueda. Los payloads cifrados permanecen en el `mmap` y solo se descifran en un `GET`.

## 4. DSL de opcodes

### 4.1 Texto-numérico

Cada instrucción termina en `0`. Respuestas: tokens decimales terminados en `0`. Error: `255 <código> 0`.

| Opcode | Forma texto | Significado |
| --- | --- | --- |
| `1` | `1 <col> <dim> 0` | Crear colección |
| `2` | `2 <col> <rec+1> <q_1+129> ... <q_dim+129> <len+1> <u32_i+1> ... 0` | Insertar |
| `3` | igual que `2` | Actualizar (el registro debe existir) |
| `4` | `4 <col> <rec+1> 0` | Borrar |
| `5` | `5 <col> <k> <q_1+129> ... <q_dim+129> 0` | Top-k |
| `6` | `6 <col> <a+1> <b+1> <zigzag(w)+1> 0` | Enlazar |
| `7` | `7 <col> 0` | Compactar y devolver estadísticas |
| `8` | `8 <col> <rec+1> 0` | Consultar enlaces |
| `9` | `9 <col> <rec+1> 0` | Leer payload (secuencia de `u32`) |

Respuesta de búsqueda:

```
5 <hits+1>  <rec+1> <score_enc>  ...  0
```

Respuesta de compactación:

```
7 <cols+1> <live+1> <frames+1> <bytes_lo+1> <bytes_hi+1> <links+1> 0
```

### 4.2 Binario

Cada instrucción es `COBS(cuerpo) 00`. El cuerpo usa enteros crudos (los ceros internos son legales):

| Opcode | Cuerpo |
| --- | --- |
| `1` | `u8=1, u32 col, u16 dim` |
| `2`/`3` | `u8 op, u32 col, u32 rec, u16 dim, i8[dim], u32 payload_len, u8[payload_len]` |
| `4` | `u8=4, u32 col, u32 rec` |
| `5` | `u8=5, u32 col, u32 k, u16 dim, i8[dim]` |
| `6` | `u8=6, u32 col, u32 a, u32 b, i32 weight` |
| `7` | `u8=7, u32 col` |
| `8` | `u8=8, u32 col, u32 rec` |
| `9` | `u8=9, u32 col, u32 rec` |

La respuesta binaria también es una secuencia de tramas COBS delimitadas por `0x00`.

## 5. Invariantes verificadas por tests

1. Ninguna trama COBS en disco contiene `0x00`; las tramas se separan solo por `0x00`.
2. Un marcador de payload en claro no aparece en el archivo `*.bdn`.
3. Todos los opcodes del DSL (texto y binario) funcionan, incluidos `rec_id = 0`, componentes `i8 = 0` y pesos `0`.
4. Reabrir el motor vía `mmap` conserva vectores, payloads, enlaces, updates y deletes.
5. `compact` reduce el log, mantiene los vivos y sobrevive a un nuevo `open`.
