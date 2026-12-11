# RAFx NVIDIA

Edição Windows do RAFx para placas NVIDIA, com launcher único.

## Instalação

1. Baixe `RAFx-NVIDIA.exe` na [release v1.2.0-preview.1](https://github.com/FaelSemW/Rafx-Nvidia/releases/tag/v1.2.0-preview.1).
2. Abra o launcher e selecione a pasta da sua cópia do jogo.
3. Abra o jogo pelo botão de iniciar.

Os ajustes salvos são mantidos. Para comparar desempenho na RTX 5060 Ti, use 1080p e DLSS Qualidade.

## Testes

Resultados de FPS serão adicionados conforme os testes forem reproduzidos. Para relatar travamentos ou oscilações, inclua GPU, driver, resolução, perfil e o trecho relevante de `%LOCALAPPDATA%\RafxVictory\logs\play.log`.

## Compilação

Use o toolchain de `rust-toolchain.toml` e execute `package.ps1` no Windows com as dependências opcionais fornecidas localmente. O launcher final é gerado em `dist`. A licença está em [LICENSE](LICENSE).
