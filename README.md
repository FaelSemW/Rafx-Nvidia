<p align="center">
  <img src="docs/rafx-logo.png" alt="Rafx-Nvidia" width="250">
</p>

<h1 align="center">Rafx-Nvidia</h1>

<p align="center">
  <strong>Camada de compatibilidade nativa Xbox Series X|S para Windows (Build NVIDIA / RTX 5060 Ti Tuned)</strong><br>
  <strong>⭐ Versão Principal / Mais Funcional: <code>RafxBeta</code> (pasta <code>beta/</code> · Aba <code>4. Beta (Instável)</code>)</strong><br>
  Launcher GUI Unificado (<code>rafx.exe</code>) + Engine Isolada <code>RafxBeta</code> + DLSS / MFG / Reflex + <code>nv-profile</code>
</p>

> [!IMPORTANT]
> **USE A VERSÃO BETA (`RafxBeta`) — É atualmente a versão MAIS FUNCIONAL, MAIS RÁPIDA e RECOMENDADA para jogar!**
>
> Embora a aba no launcher ainda leve o nome **`4. Beta (Instável)`** na interface, na prática o **`RafxBeta`** (workspace `beta/`, base `v1.1.6`) concentra **todas as correções recentes, Fast Paths de CPU/GPU, DLSS/MVFG, streaming estabilizado e picos de FPS muito superiores**.
>
> - Nos nossos testes na **RTX 5060 Ti 8 GB**, o **`RafxBeta`** alcançou **picos de `54.8 – 61.0 fps`** (gameplay estável em **`35.0 – 42.4 fps`** @ 1080p ou **`30.0 fps` travado por `819.6s`**), contra apenas **`10.5 – 12.9 fps`** no **Rafx v1.x Clássico** (que deve ser usado apenas como legado/fallback).

---

> **Aviso Legal (Apenas Cópias Próprias):** Este repositório contém **exclusivamente código-fonte, shaders de substituição próprios e scripts**. **Nenhum arquivo do jogo, executável proprietário, dump, chave ou DLL de terceiros (NVIDIA Streamline / DLSS, AMD FidelityFX, Microsoft D3D12 Agility SDK) está incluído.** Você precisa de sua própria cópia legal do título (`game_scarlett_master.exe` + `.rpf`). Projeto independente, sem afiliação ou endosso da Microsoft, NVIDIA, AMD ou dos desenvolvedores/publicadores do título. Consulte [docs/asset-policy.md](docs/asset-policy.md).

---

## ⭐ Qual Versão Usar? (`RafxBeta` vs `Rafx Clássico`)

| Critério | **`RafxBeta` (Aba `4. Beta (Instável)` / `beta/`) — ⭐ RECOMENDADO** | **`Rafx Clássico v1.x` (Abas `1–3` / `crates/rafx-*`) — Legado** |
|---|---|---|
| **Status Atual** | **Versão mais funcional hoje** (foco principal do desenvolvimento) | Runtime antigo / fallback secundário |
| **Desempenho Real (RTX 5060 Ti 8 GB)** | **Picos até `61.0 fps`** (`35.0–42.4 fps` gameplay @ 1080p / `30.0 fps` sólido) | **`10.5 – 12.9 fps`** em gameplay no Interior da Casa (estouro de VRAM) |
| **Estabilidade & Memória** | `--stream-budget` (`2500`/`3000 MB`), `nv-profile` Heap `2048 MiB`, 5 Fast Paths | Maior risco de spill PCIe em GPUs de 8 GB |
| **Pasta Isolada** | `%LOCALAPPDATA%\RafxBeta` (`RAFXBETA_HOME`) — não suja o resto | `%LOCALAPPDATA%\Rafx` |
| **Menu & Controles no Jogo** | **`F10`** (menu ao vivo completo) + **`F9`** (overlay de telemetria) | `F1` menu / `F3` painel / `F8` câmera veículo / `F9` mouse |

👉 **Como iniciar pelo caminho certo:** ao abrir o `rafx.exe`, vá direto na aba **`4. Beta (Instável)`**, configure como **`Series S + Stream 2500`** + **`NVIDIA Heap 2048 MB`** + **`8 ms (Opt.)`** e clique em **`▶ Jogar Beta (v1.1.6 Limpo)`** (ou **`Jogar Beta (v1.1.6)`** no rodapé). Também é possível compilar e rodar `beta\target\release\rafxbeta.exe` diretamente.

---

## Principais Recursos desta Edição

### 1. Engine Principal (Mais Funcional): `RafxBeta` — Aba `4. Beta (Instável)`
- **Embutida e pronta no `rafx.exe`:** o launcher embute o binário `rafxbeta.exe` + `beta/shaders/replace` e faz a extração automática ao abrir a aba **`4. Beta (Instável)`**.
- **Isolamento total em `%LOCALAPPDATA%\RafxBeta` (`RAFXBETA_HOME`):** configurações, caches de DXIL/pipelines, DirectStorage store, saves e logs ficam isolados, sem conflitar com instalações clássicas em `%LOCALAPPDATA%\Rafx`.
- **Controles prontos na interface da Aba Beta:**
  - Botão único **`Series S + Stream 2500`** (`--console series-s` + `--stream-budget 2500`), essencial em placas de 8 GB VRAM.
  - **`NVIDIA Heap 2048 MB`** / **`Heap 1024 MB (8 GB)`** (`rafxbeta nv-profile --mb ...`, Admin) para evitar crash `0x887A0005`.
  - Anti-stutter de PSO **`8 ms (Opt.)`** (`RAFXBETA_PIPELINE_WAIT_MS`), resolução customizada (`1280x720`, `1920x1080`, `2560x1440`), **DLSS / MVFG Frame Generation**, skip de intro (`-skipToIIS`), botão **`Sincronizar`**, **`Pré-compilar Beta`**, **`Overlay F9`** (`RAFXBETA_PERF_OVERLAY`) e pacote sanitizado (`rafxbeta zip-logs`).
- **5 Fast Paths de CPU/GPU ativos por padrão no `RafxBeta` (`beta/crates/rafxbeta-gpu/src/perf_flags.rs`):**
  - `RAFXBETA_FAST_HEAP_TABLES` (cache rápido de tabelas de heap)
  - `RAFXBETA_OPT_COPY_BATCH` (coalescência e lote de uploads)
  - `RAFXBETA_OPT_VIEW_MIRROR` (espelho rápido de views de descritores)
  - `RAFXBETA_OPT_LIST_REUSE` (reuso/reset rápido de command lists)
  - `RAFXBETA_OPT_RELEASE_HELD` (liberação não-bloqueante + reaper limitado de COM)

### 2. Recursos Técnicos para NVIDIA (`RTX 20 / 30 / 40 / 50`)
- **NVIDIA DLSS + Streamline + Multi-Frame Generation (MFG):** Suporte a Upscaling (`Preset M / J / K`), DLSS Frame Generation (`2x` em RTX 40, até `4x` / `6x` em RTX 50) e fallback automático para FSR 3 FG ou MFG Unlocker em RTX 20/30.
- **NVIDIA Reflex Low Latency (`nvapi64.dll`):** Sincronização da thread de atualização com o driver (`Reflex: low latency mode on`).
- **`nv-profile` Shader Heap (`1024` / `2048 MiB`):** Corrige o timeout/Device Removed `0x887A0005` (`-2005270523`) após a tela de loading causado pelo limite padrão de 512 MiB do driver NVIDIA para este título.
- **GPU Upload Heaps (`Resizable BAR`) + `ID3D12Device15` / `D3D12_OPTIONS22` (`byteviews`):** Mapeamento direto CPU -> VRAM (`way="GPU_UPLOAD"`) e views acima de 4 GiB em buffer sem remoção de dispositivo.

### 3. Launcher Unificado `Rafx` & Abas Auxiliares / Legado (`1–3`)
O `rafx.exe` abre uma interface Win32 GDI High-DPI com ícone Neon Kuromi e painel de logs rolável (`Topo` / `Fim` / `[x] Seguir`) contendo, além da aba principal **`4. Beta (Instável)`**:
- **`1. Jogar & Config` (Legado v1.x):** Seleção do executável e presets clássicos (`Modo Lite / 6 GB`, `Equilibrado`, `Qualidade`, `Ultra Perf`), travas de FPS, `Face Fix`, DLSS, Ray Tracing e prompts Xbox/PlayStation. Mantida para fallback/comparação.
- **`2. Pré-compilar (%)` (Legado v1.x):** Tradução e pré-compilação offline de pipelines/shaders do runtime clássico com barra percentual.
- **`3. Downloads & Pasta`:** Download oficial e validação de assinatura de **Microsoft D3D12 Agility SDK (`1.620.2`)**, **NVIDIA DLSS / Streamline SDK**, **AMD FidelityFX (FSR)** e **MFG Unlocker**, além de atalhos de cache.

---

## Nossos Testes & Picos de FPS (NVIDIA RTX 5060 Ti 8 GB)

Este repositório corresponde à exata árvore usada nos benchmarks da **RTX 5060 Ti** (`FaelSemW/Rafx-Nvidia`). Para a variante com otimizações específicas AMD Radeon RX, utilize o repositório irmão **[FaelSemW/Rafx-AMD](https://github.com/FaelSemW/Rafx-AMD)**.

Todos os dados abaixo foram extraídos diretamente dos logs reais de execução no hardware de teste (**NVIDIA GeForce RTX 5060 Ti 8 GB VRAM**, **CPU 12 threads lógicas** `processors="0-11"`, **Windows 11**, **Resizable BAR / `GPU_UPLOAD` ativo**, **`ID3D12Device15 byteviews` ativo**, perfil NVIDIA Shader Heap `2048 MiB`).

### Resumo Comparativo: Por que o `RafxBeta` é muito superior hoje

| Versão / Engine | Perfil & Resolução | INI / Orçamento de Streaming | Picos em Menus / Cutscenes | Picos & Faixa em Gameplay | Frame Time Típico & Notas |
|---|---|---|---|---|---|
| **Rafx v1.x (Legado)** | `series-x` High (`1080to1440`, DLSS Quality) | Padrão Series X (`~7.7–8.5 GB` demanda) | `30.0 fps` (intro) / `18.4–18.8 fps` (cutscene) | **`10.5 – 12.9 fps`** (Interior da Casa) | Estouro de VRAM (spill de `8.068 MB` para RAM via PCIe) |
| **⭐ RafxBeta (`1920x1080`, Cap 60)** | `Series S` (`--stream-budget 2500`) | Default INI do jogo + `88.837` PSOs pré-criadas | **Pico `61.0 fps`** (`60.0–61.0 fps`) | **Pico `59.9 fps`** (transições) / **`35.0 – 42.4 fps`** estável (faixa `24.7–42.4 fps`) | `16.4–16.7 ms` menu · `23.7–28.6 ms` mediana gameplay (`1.065–5.225 draws/frame`, `0 dropped`) |
| **⭐ RafxBeta (`1920x1080`, 27x High)** | `Series S` (`--stream-budget 3000`) | 27 opções em High + `lod_scale=2` + `94.379` PSOs | **Pico `60.0 fps`** (`59.6–60.0 fps`) | **Picos `37.0 – 54.8 fps`** (interiores/áreas leves) · **`16.5 – 36.0 fps`** (cidade densa) | Mediana `18.8–23.8 ms` em interiores · `6.000–12.879 draws/frame` na cidade |
| **⭐ RafxBeta (`2560x1440` QHD, 27x High)** | `Series S` (`--stream-budget 3000`) | 27 opções em High + `lod_scale=2` | **Pico `60.5 fps`** (`58.4–60.5 fps`) | **Picos `46.0 – 57.2 fps`** (interiores/transições) · **`13.9 – 35.9 fps`** (QHD aberto) | `16.5–17.1 ms` menu · `3.000–12.913 draws/frame` |
| **⭐ RafxBeta (`1920x1080`, Cap 30)** | `Series S` (`--stream-budget 2500`) | Default INI, DLSS + MVFG `4x` disponíveis | **`30.0 fps` travado** | **`30.0 fps` sólido** (pico **`30.8 fps`** em troca de cena) | Mediana **`33.2–33.4 ms`**, p95 `33.8–34.9 ms` (`4.6k–5.9k draws/frame`); sessão longa `819.6s` |

### Achados dos Logs & Comportamento Observado
- **Salto real do `RafxBeta` sobre a v1.x:** Reduzir o pool de streaming via **`Series S + Stream 2500`** (`--stream-budget 2500` ou `3000`) no `RafxBeta` eliminou o spill contínuo de textura de `8.068 MB` que travava o Rafx v1.x em `10.5–12.9 fps`.
- **Pipelines Pré-compiladas (`created_without_blob=0`):** Após o primeiro preload/cache em `%LOCALAPPDATA%\RafxBeta\cache\pipelines`, os runs em `1080p` e `1440p` iniciaram com `88.837` a `94.379` pipelines já prontas e **zero** draws perdidos por shader faltante durante gameplay (`0 without a host pipeline`).
- **Stutters pontuais de streaming / CPU `preparing`:** Em transições rápidas de cidade (`lod_scale=2` com até `12.913 draws/frame`) ou trocas bruscas de área em sessões longas (`819.6s`), ainda podem ocorrer micro-travadas momentâneas de streaming (quedas breves para ~`10 fps` com frame spikes de `>595 ms`) e, em sessões muito longas sob carga extrema, eventual `0x80000003` interno do binário do título.
- **Bug cosmético conhecido no overlay de métricas:** Em GPUs NVIDIA e AMD de 8 GB, o overlay in-game pode reportar teto visual fixo de `6.6 GB` de VRAM e `GPU 100%` mesmo quando o contador de **FPS** e o consumo real no driver estão normais.

---

## Configuração Recomendada (`RafxBeta` em NVIDIA RTX 8 GB — ex: RTX 5060 Ti)

Para melhor equilíbrio entre estabilidade, nitidez e suavidade na aba **`4. Beta (Instável)`**:

| Ajuste | Valor Recomendado (`Aba 4. Beta`) | Por quê? |
|---|---|---|
| **Console** | `Series S` (botão **`Series S + Stream 2500`**) | Mantém o footprint de render targets compatível com 8 GB VRAM |
| **Stream Budget (`--stream-budget`)** | `2500` (ou `3000` com `lod_scale` moderado) | Evita overflow para RAM compartilhada sem sacrificar streaming próximo |
| **NVIDIA Shader Heap (`nv-profile`)** | **`NVIDIA Heap 2048 MB`** (`2048 MiB`, Admin) | Previne crash DXGI `0x887A0005` após a tela de loading |
| **Resolução** | `1920x1080` | Pico de `42.4–54.8 fps` em gameplay (ou `2560x1440` se aceitar `14–36 fps`) |
| **Upscaler / Escala** | `DLSS` (`Preset M` / `Quality`) | Mantém carga de pixel baixa com excelente reconstrução |
| **Cap de FPS** | `30` (travado liso) ou `60` (picos altos) | `30 FPS` segura frame times de `33.3 ms`; `60 FPS` libera até `54.8–61 fps` |
| **Pipeline Wait (`RAFXBETA_PIPELINE_WAIT_MS`)** | **`8 ms (Opt.)`** (`8` ms) | Limita espera por criação de pipelines em movimento no mundo |

---

## Como Usar (Guia Rápido — Modo BETA Recomendado)

> [!NOTE]
> **Importante:** na interface do launcher, clique sempre na aba **`4. Beta (Instável)`** para jogar — apesar do sufixo `(Instável)` no nome da aba, **essa é a versão mais funcional atualmente**.

1. Tenha o dump legal do jogo em uma pasta fora do repositório (ex: contendo `game_scarlett_master.exe` e arquivos `.rpf`).
2. Abra o **`rafx.exe`** (ou compile seguindo a seção abaixo) e acesse diretamente a aba **`4. Beta (Instável)`**.
3. Baixe o **NVIDIA DLSS SDK** e (no Windows 10) o **D3D12 Agility SDK `1.620.2`** (disponíveis na aba **`4. Beta (Instável)`** ou em **`3. Downloads & Pasta`**).
4. Aplique uma única vez o perfil **`NVIDIA Heap 2048 MB`** (ou **`Heap 1024 MB (8 GB)`**) para evitar crash `0x887A0005`.
5. Clique em **`Auto-Detectar`** ou **`Procurar...`** para apontar `game_scarlett_master.exe` (e use **`Sincronizar`** caso tenha copiado configs).
6. Clique em **`Series S + Stream 2500`** e deixe **`8 ms (Opt.)`** ativo.
7. Na primeira execução de uma nova build, clique em **`Pré-compilar Beta`**.
8. Clique em **`▶ Jogar Beta (v1.1.6 Limpo)`** (ou **`Jogar Beta (v1.1.6)`** no rodapé).

### Atalhos no Jogo
- **⭐ Engine BETA (`RafxBeta` — Recomendada):** **`F10`** (menu completo ao vivo + idioma + controles + DLSS/FG/overlay) e **`F9`** (toggle do `Overlay F9`).
- **Engine Clássica (`Rafx` v1.x Legado):** `F1` (menu), `F3` (painel de status), `F8` (centralização de câmera em veículos), `F9` (liga/desliga câmera no mouse).

---

## Compilação a partir do Código-Fonte (`RafxBeta` em Primeiro Lugar)

Requisitos no Windows:
- **Rust toolchain (`stable-x86_64-pc-windows-msvc`)** (veja `beta/rust-toolchain.toml` e `rust-toolchain.toml`)
- **Visual Studio 2022 / Build Tools** com C++ (`MSVC`) + Windows 10/11 SDK (`dxcompiler` / `d3d12`)

```powershell
# 1. [RECOMENDADO] Compilar a engine principal RafxBeta isolada -> beta\target\release\rafxbeta.exe
cargo build --release --manifest-path .\beta\Cargo.toml

# 2. Compilar o launcher unificado rafx.exe (embute rafxbeta.exe + beta\shaders\replace + rafx.ico) -> target\release\rafx.exe
cargo build --release -p rafx --bin rafx
```

### Exemplo de execução direta via CLI (`rafxbeta.exe`)
Caso prefira rodar o binário **`rafxbeta.exe`** diretamente sem abrir o launcher (após aplicar `nv-profile --mb 2048` uma vez como Admin):

```powershell
.\beta\target\release\rafxbeta.exe nv-profile --mb 2048
.\beta\target\release\rafxbeta.exe --console series-s --stream-budget 2500 --execute "C:\Caminho\Do\Jogo\game_scarlett_master.exe"
```

> **Nota sobre Redistributables:** Nenhum SDK proprietário vai no Git. O launcher baixa automaticamente NVIDIA DLSS/Streamline (`scripts/get-nvidia-sdks.ps1`), AMD FSR (`scripts/get-amd-fsr.ps1`) e Microsoft D3D12 (`scripts/get-d3d12.ps1`) para a pasta isolada do usuário.

---

## Estrutura do Repositório

- **`beta/` — ⭐ [ENGINE PRINCIPAL / MAIS FUNCIONAL]** Workspace isolado do **`RafxBeta`** (base `v1.1.6`), seus tradutores/otimizações DX12 (`crates/rafxbeta-*`) e shaders de substituição (`beta/shaders/replace/`).
- **`apps/rafx/`** — Executável unificado (`rafx.exe`): Launcher Win32 GUI (`beta.rs`, `beta_tab.rs`, `build.rs` com `rafx.ico` Neon Kuromi), integrando a aba **`4. Beta (Instável)`** e as abas clássicas.
- **`scripts/`** — Scripts auxiliares para download de SDKs (`get-nvidia-sdks.ps1`, `get-d3d12.ps1`, `get-amd-fsr.ps1`, `get-mfg-unlocker.ps1`), execução e telemetria.
- **`docs/`** — Logo oficial (`docs/rafx-logo.png`), arquitetura, troubleshooting e política de ativos ([docs/asset-policy.md](docs/asset-policy.md)).
- **`crates/rafx-*/`** — Crates do runtime clássico v1.x (legado/fallback: `rafx-core`, `rafx-loader`, `rafx-hle`, `rafx-gpu`, `rafx-shader`, `rafx-formats`, `rafx-game`, `rafx-xdk`).
