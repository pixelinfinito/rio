# Instale, atualize e remova o Rio

## Objetivo

Instalar um executável verificável do Rio, confirmar a versão em uso e saber como atualizar, fixar ou remover a instalação.

## Pré-requisitos

- Linux, macOS ou Windows em x64 ou arm64, com acesso ao GitHub.
- Por enquanto o Rio publica apenas **pré-versões**: o instalador escolhe a versão estável mais recente assim que existir e usa a pré-versão mais recente até lá.
- Compilar a partir do código-fonte exige a versão do Rust fixada em `rust-toolchain.toml`.

## Passos

### Linux e macOS

```sh
curl -fsSL https://raw.githubusercontent.com/pixelinfinito/rio/main/scripts/install.sh | sh
```

O instalador Unix mostra a versão instalada e grava `rio` em `~/.local/bin`. Adicione esse diretório ao `PATH` se necessário.

Para usar os exemplos com `sh install.sh` abaixo, salve uma cópia local do script. [Baixar install.sh](https://raw.githubusercontent.com/pixelinfinito/rio/main/scripts/install.sh)

### Windows (PowerShell 5.1 ou 7)

```powershell
Invoke-RestMethod -UseBasicParsing -ErrorAction Stop https://raw.githubusercontent.com/pixelinfinito/rio/main/scripts/install.ps1 | ForEach-Object { & ([scriptblock]::Create($_)) }
```

O instalador mostra a versão instalada e adiciona `%LOCALAPPDATA%\Programs\rio\bin` ao `PATH` do usuário. Abra um novo terminal para executar `rio`.

Salve uma cópia local para usar opções como `-NoModifyPath` ou executar `.\install.ps1 -Uninstall`. [Baixar install.ps1](https://raw.githubusercontent.com/pixelinfinito/rio/main/scripts/install.ps1)

### Fixe uma versão, mude o diretório ou use um espelho

- **Fixar tag ou diretório personalizado:** passe `--version TAG --install-dir DIRETORIO` ao `install.sh` (ou `-Version TAG -InstallDir DIRETORIO` ao `install.ps1`), substituindo pelos valores reais.
- **Variáveis de ambiente equivalentes:** `RIO_VERSION` e `RIO_INSTALL_DIR` também funcionam; opções na linha de comando têm prioridade.
- **Atualizar ou rebaixar:** execute o instalador novamente com a versão desejada; o executável é substituído de forma atômica após um teste rápido.
- **Espelhos e pacotes offline:** defina `RIO_DOWNLOAD_BASE` com um espelho HTTPS ou diretório local contendo os arquivos da versão e `SHA256SUMS`; a verificação de checksum continua obrigatória.

### Compilar a partir do código-fonte

Instale a versão do Rust definida em `rust-toolchain.toml` e execute:

```sh
cargo install --path crates/rio-cli --locked
```

Compilações a partir de pacotes sem metadados Git podem definir `RIO_BUILD_VERSION` e `RIO_BUILD_COMMIT` explicitamente.

### Remover o Rio

- **Remoção via instalador:** execute `sh install.sh --uninstall` ou `.\install.ps1 -Uninstall` (`RIO_UNINSTALL=1`). A configuração pessoal é preservada por padrão.
- **Remover também a configuração pessoal:** acrescente `--purge` / `-Purge` (`RIO_PURGE=1`) somente se quiser apagar suas configurações pessoais.
- **Remoção de compilação local:** execute `cargo uninstall rio-cli`.
- Caches de repositórios (`.rio/cache`) não são buscados nem apagados automaticamente; faça a limpeza de forma deliberada se necessário.

## Resultados esperados

- `rio --version` mostra a versão, a plataforma de destino e o commit da compilação.
- Os instaladores verificam o checksum `SHA-256` de cada arquivo antes de instalar.
- Para verificar a procedência criptográfica de um arquivo baixado, execute:

```sh
gh attestation verify ARQUIVO --repo pixelinfinito/rio
```

(Substitua `ARQUIVO` pelo nome real do arquivo baixado.)

## Solução de problemas

- **`rio: command not found`:** confira se o diretório de instalação (`~/.local/bin` no Unix ou `%LOCALAPPDATA%\Programs\rio\bin` no Windows) está no `PATH` e abra um novo terminal no Windows.
- **Nenhuma versão encontrada:** o instalador avisa quando não há versão publicada; escolha uma tag publicada existente ou compile do código-fonte em vez de presumir disponibilidade a partir de exemplos.
- **Divergência de checksum:** interrompa imediatamente e baixe novamente o arquivo e o `SHA256SUMS` da mesma versão.

## Próximos passos

[Execute a primeira revisão local](review.md).

## Capturas de tela

![Confira versão, plataforma e commit instalados.](../assets/cli-version.png)

Confira versão, plataforma e commit instalados. Dados demonstrativos · renderizador real do Rio · [Transcrição textual](../assets/cli-version.txt).

![A ajuda inicial lista os fluxos disponíveis.](../assets/cli-help.png)

A ajuda inicial lista os fluxos disponíveis. Dados demonstrativos · renderizador real do Rio · [Transcrição textual](../assets/cli-help.txt).
