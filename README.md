# BDN Suite — Software Empresarial BDN

Suite empresarial modular, ligera y autoalojada. Un único binario Rust sirve la API JSON y la interfaz web en JavaScript vanilla. Todos los registros viven en **BDN (Base de Datos numérica)**: payloads cifrados con ChaCha20-Poly1305 y búsqueda vectorial top-k real.

Compatible con Ubuntu 22.04 / 24.04 / 26.04 LTS y con el modo reverse-proxy de **ServerFlesk**.

## English

BDN Suite is a modular enterprise suite for Linux. The backend is a single Rust binary (`axum` + `tokio` + BDN). The web UI is embedded vanilla JavaScript, so production needs no Node.js runtime.

### Modules

Each module can be enabled or disabled from Settings or `bdn-suite.toml`:

1. **CRM** — customers, leads, pipeline, follow-ups
2. **ERP** — invoices (VAT/IVA), products, purchase orders
3. **CPM / EPM** — department budgets, planned vs actual, variance
4. **HCM / HR** — employees, clock-in/out, leave, payroll summary
5. **BI & Analytics** — live KPIs across active modules, SVG charts, CSV export
6. **PM** — projects and Kanban tasks
7. **SCM / WMS** — warehouses, bins, stock movements, low-stock alerts, shipments
8. **ITSM** — tickets, SLA, similar resolved tickets via BDN search

### Build

```bash
# Portable x86-64 build. Do not use target-cpu=native.
RUSTFLAGS="-C target-cpu=x86-64" cargo build --release
strip target/release/bdn-suite
cargo test
```

The BDN engine keeps runtime AVX2 dispatch (`is_x86_feature_detected!("avx2")`) while the binary stays runnable on generic x86-64 CPUs, including AMD EPYC-Milan.

### Run

```bash
cp bdn-suite.example.toml bdn-suite.toml
./bdn-suite --config bdn-suite.toml --seed-demo
# open http://127.0.0.1:8090/  user: admin  token: change-me
```

### Install

```bash
sudo ./install.sh --lang es --modules all --port 8090 --mode standalone --seed-demo
sudo ./install.sh --lang es --modules all --port 8090 --domain empresa.example --mode serverflesk --non-interactive
```

Install paths: `/usr/local/bin/bdn-suite`, `/etc/bdn-suite/bdn-suite.toml`, `/var/lib/bdn-suite/`, `bdn-suite.service`.

In ServerFlesk mode the installer writes `/etc/nginx/fresk-apps/<domain>/server/zz-bdn-suite.conf` and binds the service to `127.0.0.1`, without touching ServerFlesk ports or certificates.

## Español

BDN Suite es una suite empresarial modular para Linux. El backend es un único binario Rust y la interfaz web va embebida, sin Node.js en producción.

### Módulos

Cada módulo se activa o desactiva desde Ajustes o desde `bdn-suite.toml`: CRM, ERP, CPM/EPM, HCM/RR. HH., BI, PM, SCM/SGA e ITSM. La barra superior busca en todos los módulos activos con el motor vectorial BDN y muestra la latencia.

### Compilar

```bash
RUSTFLAGS="-C target-cpu=x86-64" cargo build --release
strip target/release/bdn-suite
cargo test
```

No use `target-cpu=native`: el binario debe funcionar en cualquier CPU x86-64. BDN sigue usando AVX2 en tiempo de ejecución cuando el procesador lo ofrece.

### Arrancar

```bash
cp bdn-suite.example.toml bdn-suite.toml
./bdn-suite --config bdn-suite.toml --seed-demo
```

Abra `http://127.0.0.1:8090/`. Usuario `admin` y el token de `bdn-suite.toml`. El idioma por defecto es español y se puede cambiar al inglés en la barra superior.

### Instalar en Ubuntu LTS

```bash
sudo ./install.sh --lang es --modules all --port 8090 --mode standalone
sudo ./install.sh --mode serverflesk --domain empresa.example --port 8090 --non-interactive
```

El instalador crea el usuario de sistema `bdn-suite`, el servicio systemd endurecido y, en modo ServerFlesk, el snippet Nginx listo para `/bdn-suite/`.

## Datos en BDN

- Archivo `suite.bdn` + `suite.bdn.key` en el directorio de datos
- Cada registro de módulo se serializa a JSON y se guarda como payload opaco cifrado
- El texto del registro se convierte en un vector int8 determinista para la búsqueda top-k
- La búsqueda global, la de cada módulo y los tickets similares de ITSM usan `Engine::search_f32`

## Licencia

MIT

## Descarga

Paquete Linux x86-64: https://github.com/gonzalolinaresamezcua/bdn-suite/releases/latest/download/bdn-suite-linux-x86_64.tar.gz

Instalación en una línea:

```bash
curl -fsSL https://raw.githubusercontent.com/gonzalolinaresamezcua/bdn-suite/main/install.sh | sudo bash
```

Compatible con Ubuntu 22.04 / 24.04 / 26.04 LTS y con el modo reverse-proxy de [ServerFlesk](https://serverflesk.es).

Motor BDN: [gonzalolinaresamezcua/bdn](https://github.com/gonzalolinaresamezcua/bdn)

Licencia MIT.

## Páginas oficiales

- [Página oficial de Software Empresarial BDN](https://serverflesk.es/software_empresarial/)
- [Página oficial de BDN](https://serverflesk.es/bdn/)
- [ServerFlesk](https://serverflesk.es)
