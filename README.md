<p align="center">
  <img src="docs/rafx-logo.png" alt="Rafx-Nvidia — Dark Roxo Kuromi Edition" width="250">
</p>

<h1 align="center">Rafx-Nvidia — Dark Roxo Kuromi Edition</h1>

<p align="center">
  <strong>Camada de compatibilidade nativa Xbox Series X|S para Windows (Build NVIDIA / RTX 5060 Ti Tuned)</strong><br>
  Launcher GUI Unificado (<code>rafx.exe</code>) + Engine Isolada <code>RafxBeta</code> + DLSS / MFG / Reflex + Pré-compilação com Progresso (%)
</p>

---

> **Aviso Legal (Apenas Cópias Próprias):** Este repositório contém **exclusivamente código-fonte, shaders de substituição próprios e scripts**. **Nenhum arquivo do jogo, executável proprietário, dump, chave ou DLL de terceiros (NVIDIA Streamline / DLSS, AMD FidelityFX, Microsoft D3D12 Agility SDK) está incluído.** Você precisa de sua própria cópia legal do título (`game_scarlett_master.exe` + `.rpf`). Projeto independente, sem afiliação ou endosso da Microsoft, NVIDIA, AMD ou dos desenvolvedores/publicadores do título. Consulte [docs/asset-policy.md](docs/asset-policy.md).

---

## O que é o `Rafx-Nvidia`

**Rafx-Nvidia** é o fork customizado focado em **GPUs NVIDIA GeForce** (tendo como referência principal testes extensivos na **RTX 5060 Ti 8 GB**), unificando o runtime estável clássico (**Rafx**) e a engine experimental isolada (**RafxBeta**, base `v1.1.6`) dentro de um único executável GUI (`rafx.exe`) com identidade visual **Dark Roxo Cute / Neon Kuromi** (`apps/rafx/rafx.ico` + `docs/rafx-logo.png`).

Este repositório corresponde à exata árvore usada nos benchmarks e sessões da **RTX 5060 Ti** (`FaelSemW/Rafx-Nvidia`). Para a variante com otimizações específicas de driver/pipeline AMD Radeon RX, utilize o repositório irmão **[FaelSemW/Rafx-AMD](https://github.com/FaelSemW/Rafx-AMD)**.

---

## Principais Recursos desta Edição

### 1. Launcher Unificado `Rafx` (`Dark Roxo Cute`)
Em vez de depender de arquivos `.cmd` manuais ou janelas de terminal soltas, o `rafx.exe` abre uma interface Win32 GDI High-DPI com ícone Neon Kuromi e painel de logs rolável (`Topo` / `Fim` / `[x] Seguir`), dividida em 4 abas:

1. **`1. Jogar & Config`**:
   - Seleção automática (`Auto-Detectar`) ou manual do `game_scarlett_master.exe` e detecção automática de GPU, VRAM e RAM.
   - Perfis prontos por hardware: **Modo Lite / 6 GB**, **Equilibrado (Series S / 8 GB)**, **Qualidade (Series X)**, **Ultra Perf** e **Personalizado**.
   - Travas e controles diretos para **30 FPS Real / 45 / 60 / 120 FPS**, **Face Fix (`RAFX_LEAVE_OUT=731a39171b568298`)** ativado por padrão, **DLSS** (`Quality` / `Balanced` / `Performance` / `Ultra Perf` / `DLAA`) com seleção de preset (`Auto`, `M`, `J`, `K`), **Frame Generation (`0x` a `6x`)**, Ray Tracing (`Off` / `Software` / `Hardware`), Mouse & Teclado (`F9` toggle, `F8` auto-center de veículo, `F1` menu / `F3` painel) e prompts Xbox/PlayStation.
2. **`2. Pré-compilar (%)`**:
   - Tradução e pré-compilação offline de pipelines/shaders antes de abrir o jogo, com barra de progresso em percentual em tempo real no launcher.
3. **`3. Downloads & Pasta`**:
   - Download e verificação em 1 clique direto das fontes oficiais (com validação de assinatura digital): **Microsoft D3D12 Agility SDK (`1.620.2`)**, **NVIDIA DLSS / Streamline SDK**, **AMD FidelityFX (FSR)** e **MFG Unlocker**.
   - Atalhos para abrir `%LOCALAPPDATA%\Rafx` e limpar cache quando necessário.
4. **`4. Beta (Instável)` — Runtime Isolado `RafxBeta`**:
   - Embute o binário `rafxbeta.exe` + `shader-replace` no próprio `rafx.exe` e extrai automaticamente ao clicar na aba.
   - **Isolamento total:** configurações, caches de DXIL/pipelines, DirectStorage store, saves e logs ficam estritamente em `%LOCALAPPDATA%\RafxBeta` (`RAFXBETA_HOME`), sem tocar nos dados de `%LOCALAPPDATA%\Rafx`.
   - Controles integrados para **`--stream-budget`**, **Anti-Stutter PSO (`RAFXBETA_PIPELINE_WAIT_MS`, ex: `8 ms (Opt.)`)**, resolução customizada (`1280x720`, `1920x1080`, `2560x1440`), **DLSS / MVFG Frame Generation**, perfil **`nv-profile` (1024 / 2048 MiB Admin)** para evitar crash `0x887A0005`, skip de intro (`-skipToIIS`), overlay de telemetria (`RAFXBETA_PERF_OVERLAY`) e geração de pacote sanitizado (`rafxbeta zip-logs`).

### 2. Recursos Técnicos para NVIDIA (`RTX 20 / 30 / 40 / 50`)
- **NVIDIA DLSS + Streamline + Multi-Frame Generation (MFG):** Suporte a Upscaling (`Preset M / J / K`), DLSS Frame Generation (`2x` em RTX 40, até `4x` / `6x` em RTX 50) e fallback automático para FSR 3 FG ou MFG Unlocker em RTX 20/30.
- **NVIDIA Reflex Low Latency (`nvapi64.dll`):** Sincronização da thread de atualização com o driver (`Reflex: low latency mode on`).
- **`nv-profile` Shader Heap (`1024` / `2048 MiB`):** Corrige o timeout/Device Removed `0x887A0005` (`-2005270523`) após a tela de loading causado pelo limite padrão de 512 MiB do driver NVIDIA para este título.
- **GPU Upload Heaps (`Resizable BAR`) + `ID3D12Device15` / `D3D12_OPTIONS22` (`byteviews`):** Mapeamento direto CPU -> VRAM (`way="GPU_UPLOAD"`) e views acima de 4 GiB em buffer sem remoção de dispositivo.
- **5 Fast Paths de CPU/GPU ativos por padrão no `RafxBeta` (`perf_flags.rs`):**
  - `RAFXBETA_FAST_HEAP_TABLES` (cache rápido de tabelas de heap)
  - `RAFXBETA_OPT_COPY_BATCH` (coalescência e lote de uploads)
  - `RAFXBETA_OPT_VIEW_MIRROR` (espelho rápido de views de descritores)
  - `RAFXBETA_OPT_LIST_REUSE` (reuso/reset rápido de command lists)
  - `RAFXBETA_OPT_RELEASE_HELD` (liberação não-bloqueante + reaper limitado de COM)

---

## Nossos Testes & Picos de FPS (NVIDIA RTX 5060 Ti 8 GB)

Todos os dados abaixo foram extraídos diretamente dos logs reais de execução no hardware de teste (**NVIDIA GeForce RTX 5060 Ti 8 GB VRAM**, **CPU 12 threads lógicas** `processors="0-11"`, **Windows 11**, **Resizable BAR / `GPU_UPLOAD` ativo**, **`ID3D12Device15 byteviews` ativo**, perfil NVIDIA Shader Heap `2048 MiB`).

### Resumo Comparativo de Performance

| Versão / Engine | Perfil & Resolução | INI / Orçamento de Streaming | Picos em Menus / Cutscenes | Picos & Faixa em Gameplay | Frame Time Típico & Notas |
|---|---|---|---|---|---|
| **Rafx v1.x (Legado)** | `series-x` High (`1080to1440`, DLSS Quality) | Padrão Series X (`~7.7–8.5 GB` demanda) | `30.0 fps` (intro) / `18.4–18.8 fps` (cutscene) | **`10.5 – 12.9 fps`** (Interior da Casa) | Estouro de VRAM (spill de `8.068 MB` para RAM via PCIe) |
| **RafxBeta (`1920x1080`, Cap 60)** | `Series S` (`--stream-budget 2500`) | Default INI do jogo + `88.837` PSOs pré-criadas | **Pico `61.0 fps`** (`60.0–61.0 fps`) | **Pico `59.9 fps`** (transições) / **`35.0 – 42.4 fps`** estável (faixa `24.7–42.4 fps`) | `16.4–16.7 ms` menu · `23.7–28.6 ms` mediana gameplay (`1.065–5.225 draws/frame`, `0 dropped`) |
| **RafxBeta (`1920x1080`, 27x High)** | `Series S` (`--stream-budget 3000`) | 27 opções em High + `lod_scale=2` + `94.379` PSOs | **Pico `60.0 fps`** (`59.6–60.0 fps`) | **Picos `37.0 – 54.8 fps`** (interiores/áreas leves) · **`16.5 – 36.0 fps`** (cidade densa) | Mediana `18.8–23.8 ms` em interiores · `6.000–12.879 draws/frame` na cidade |
| **RafxBeta (`2560x1440` QHD, 27x High)** | `Series S` (`--stream-budget 3000`) | 27 opções em High + `lod_scale=2` | **Pico `60.5 fps`** (`58.4–60.5 fps`) | **Picos `46.0 – 57.2 fps`** (interiores/transições) · **`13.9 – 35.9 fps`** (QHD aberto) | `16.5–17.1 ms` menu · `3.000–12.913 draws/frame` |
| **RafxBeta (`1920x1080`, Cap 30)** | `Series S` (`--stream-budget 2500`) | Default INI, DLSS + MVFG `4x` disponíveis | **`30.0 fps` travado** | **`30.0 fps` sólido** (pico **`30.8 fps`** em troca de cena) | Mediana **`33.2–33.4 ms`**, p95 `33.8–34.9 ms` (`4.6k–5.9k draws/frame`); sessão longa `819.6s` |

### Achados dos Logs & Comportamento Observado
- **Impacto do Streaming Budget em 8 GB (`Series S` + `2500–3000 MB`):** Reduzir o pool de streaming do padrão de `3977 MB` para `2500 MB` ou `3000 MB` eliminou o spill contínuo de textura que travava o Rafx v1.x em `10.5–12.9 fps`.
- **Pipelines Pré-compiladas (`created_without_blob=0`):** Após o primeiro preload/cache em `%LOCALAPPDATA%\RafxBeta\cache\pipelines`, os runs em `1080p` e `1440p` iniciaram com `88.837` a `94.379` pipelines já prontas e **zero** draws perdidos por shader faltante durante gameplay (`0 without a host pipeline`).
- **Stutters pontuais de streaming / CPU `preparing`:** Em transições rápidas de cidade (`lod_scale=2` com até `12.913 draws/frame`) ou trocas bruscas de área em sessões longas (`819.6s`), ocorrem micro-travadas momentâneas de streaming (quedas breves para ~`10 fps` com frame spikes de `>595 ms`) e, em sessões muito longas sob carga extrema, eventual `0x80000003` interno do binário do título.
- **Bug cosmético conhecido no overlay de métricas:** Em GPUs NVIDIA e AMD de 8 GB, o overlay in-game pode reportar teto visual fixo de `6.6 GB` de VRAM e `GPU 100%` mesmo quando o contador de **FPS** e o consumo real no driver estão normais.

---

## Configuração Recomendada (NVIDIA RTX 8 GB — ex: RTX 5060 Ti)

Para melhor equilíbrio entre estabilidade, nitidez e suavidade:

| Ajuste | Valor Recomendado (`Aba 4. Beta`) | Por quê? |
|---|---|---|
| **Console** | `Series S` | Mantém o footprint de render targets compatível com 8 GB VRAM |
| **Stream Budget (`--stream-budget`)** | `2500` (ou `3000` com `lod_scale` moderado) | Evita overflow para RAM compartilhada sem sacrificar streaming próximo |
| **NVIDIA Shader Heap (`nv-profile`)** | `2048 MiB` (Admin) | Previne crash DXGI `0x887A0005` após a tela de loading |
| **Resolução** | `1920x1080` | Pico de `42.4–54.8 fps` em gameplay (ou `2560x1440` se aceitar `14–36 fps`) |
| **Upscaler / Escala** | `DLSS` (`Preset M` / `Quality`) | Mantém carga de pixel baixa com excelente reconstrução |
| **Cap de FPS** | `30` (travado liso) ou `60` (picos altos) | `30 FPS` segura frame times de `33.3 ms`; `60 FPS` libera até `54.8–61 fps` |
| **Pipeline Wait (`RAFXBETA_PIPELINE_WAIT_MS`)** | `8` ms (`8 ms (Opt.)`) | Limita espera por criação de pipelines em movimento no mundo |

---

## Como Usar (Guia Rápido)

1. Tenha o dump legal do jogo em uma pasta fora do repositório (ex: contendo `game_scarlett_master.exe` e arquivos `.rpf`).
2. Abra o **`rafx.exe`** (ou compile seguindo a seção abaixo).
3. Na aba **`3. Downloads & Pasta`** (para o modo Estável) ou diretamente na aba **`4. Beta (Instável)`**:
   - Baixe o **NVIDIA DLSS SDK** e (no Windows 10) o **D3D12 Agility SDK `1.620.2`**.
   - Se usar placa NVIDIA, aplique uma única vez **`NVIDIA Heap 2048 MB`** (ou `Heap 1024 MB (8 GB)`) no card **`Estabilidade NVIDIA`**.
4. Clique em **`Procurar...`** / **`Auto-Detectar`** para selecionar `game_scarlett_master.exe`.
5. Clique em **`Pré-compilar Beta`** (ou **`Pré-compilar Tudo (%)`** no modo estável) na primeira execução de cada versão nova.
6. Clique em **`Jogar Beta (v1.1.6)`** ou **`Abrir Americas | Rafx`**.

### Atalhos no Jogo
- **Engine Estável (`Rafx`):** **`F1`** (menu completo), **`F3`** (painel de status), **`F8`** (centralização de câmera em veículos), **`F9`** (liga/desliga câmera no mouse).
- **Engine Beta (`RafxBeta`):** **`F10`** (menu completo + idioma + controles + upscaler/FG/overlay).

---

## Compilação a partir do Código-Fonte

Requisitos no Windows:
- **Rust toolchain (`stable-x86_64-pc-windows-msvc`)** (veja `rust-toolchain.toml` e `beta/rust-toolchain.toml`)
- **Visual Studio 2022 / Build Tools** com C++ (`MSVC`) + Windows 10/11 SDK (`dxcompiler` / `d3d12`)

Passos para compilar o executável unificado `rafx.exe` com o `rafxbeta.exe` embutido:

```powershell
# 1. Compilar a engine Beta isolada (gera beta\target\release\rafxbeta.exe)
cargo build --release --manifest-path .\beta\Cargo.toml

# 2. Compilar o launcher e runtime principal (embute rafxbeta.exe + beta\shaders\replace + rafx.ico)
cargo build --release -p rafx --bin rafx
```

O binário final ficará em `target\release\rafx.exe`.

> **Nota sobre Redistributables:** Nenhum SDK proprietário vai no Git. O launcher baixa automaticamente NVIDIA DLSS/Streamline (`scripts/get-nvidia-sdks.ps1`), AMD FSR (`scripts/get-amd-fsr.ps1`) e Microsoft D3D12 (`scripts/get-d3d12.ps1`) para a pasta isolada do usuário.

---

## Estrutura do Repositório

- `apps/rafx/` — Executável unificado: runtime clássico + Launcher Win32 Dark Roxo + aba `4. Beta (Instável)` (`beta.rs`, `beta_tab.rs`, `build.rs` com `rafx.ico` Neon Kuromi).
- `crates/rafx-*/` — Crates do runtime clássico (`rafx-core`, `rafx-loader`, `rafx-hle`, `rafx-gpu`, `rafx-shader`, `rafx-formats`, `rafx-game`, `rafx-xdk`).
- `beta/` — Workspace isolado do `RafxBeta` (base comunitária `v1.1.6`), seus tradutores/otimizações DX12 (`crates/rafxbeta-*`) e shaders de substituição (`beta/shaders/replace/`).
- `scripts/` — Scripts auxiliares para download de SDKs (`get-nvidia-sdks.ps1`, `get-d3d12.ps1`, `get-amd-fsr.ps1`, `get-mfg-unlocker.ps1`), execução e telemetria.
- `docs/` — Logo oficial (`docs/rafx-logo.png`), arquitetura, troubleshooting e política de ativos ([docs/asset-policy.md](docs/asset-policy.md)).
