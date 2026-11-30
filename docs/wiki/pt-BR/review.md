# Sua primeira revisão local

## Objetivo

Revisar uma pequena alteração, entender o que foi verificado e decidir o que corrigir. As verificações locais não exigem conta Cloudflare nem chave de modelo.

## Pré-requisitos

[Instale o Rio](installation.md), abra uma árvore de trabalho Git e instale as dependências e ferramentas do próprio projeto. O Rio usa as ferramentas já instaladas no projeto e não as instala por você:

- **TypeScript:** `tsc`, ESLint, Vitest ou Jest
- **Python:** Pyright ou mypy, Ruff, pytest, `coverage.py`
- **Rust:** Cargo e, opcionalmente, Clippy, `rustfmt` e `cargo-llvm-cov`

## Passos

1. Faça uma alteração pequena e intencional no código do projeto.
2. Execute `rio doctor` e resolva os impedimentos de prontidão indicados.
3. Execute `rio review` para a [interface interativa](tui.md), ou `rio review --no-tui` para saída contínua em texto.
4. Leia os resultados das verificações antes de interpretar os achados. Corrija um problema confirmado e execute novamente.

### Escolha o que revisar

| Comando | O que revisa |
| --- | --- |
| `rio review` | Árvore de trabalho, alterações preparadas e arquivos novos não ignorados contra `HEAD` |
| `rio review --staged` | Índice preparado contra `HEAD`; exclui alterações não preparadas |
| `rio review --base origin/main` | Commits do `HEAD` contra a base comum; exclui edições locais |
| `rio review --pr 123` | Um pull request do GitHub pelo [endpoint e App instalado](github.md) |

### Formatos de exportação e perfis

- **JSON / scripts / agentes:** `rio review --format json > report.json` (o progresso vai para `stderr`).
- **Markdown / SARIF:** `--format md` gera Markdown; `--format sarif` gera SARIF 2.1.0 para análise de código.
- **Perfis:** `--profile NOME_OU_CAMINHO` seleciona um [perfil](profiles.md).

![Selecione alterações da árvore de trabalho, preparadas ou da branch e confira as ferramentas.](../assets/review-00-start.png)

Escolha as alterações antes de executar. Dados demonstrativos · [Transcrição textual](../assets/review-00-start.txt).

## Resultados esperados

- A saída exibe a seleção, o perfil, o identificador da execução, o resultado de cada verificação (aprovada, com achados, falha ou ignorada) e os achados com evidências.
- Sem endpoint, as etapas de modelos aparecem explicitamente como **adiadas**, enquanto as verificações locais continuam executando.
- Uma árvore sem alterações exibe `No changes to review.`
- Nenhum achado com verificações ignoradas ou falhas **não** comprova que a revisão inteira passou.

## Solução de problemas

- **`dependency_mismatch`:** sincronize as dependências instaladas com o lockfile selecionado.
- **Ferramenta ausente:** instale o verificador, linter ou ferramenta de cobertura fixados pelo projeto.
- **Modo offline (`--offline`):** impede as requisições de rede do Rio (incluindo auditoria online de dependências), mas ferramentas e testes do projeto **não** ficam isolados da rede. Use isolamento externo quando necessário.
- **Limitações de repositórios Git:**
  - Índices com conflitos são recusados nas seleções de árvore de trabalho e alterações preparadas.
  - Comparações de branches precisam do histórico da base comum; aprofunde clones rasos antes.
  - Disponibilize os objetos ausentes de clones parciais antes de executar: o Rio não os busca.
  - Repositórios bare são recusados; submódulos permanecem gitlinks e arquivos LFS permanecem ponteiros. Worktrees vinculadas e checkouts esparsos funcionam com essas limitações.
- **Interrupções (`Ctrl-C` / `SIGTERM`):** a primeira interrupção preserva um relatório parcial; a segunda encerra os processos restantes e retorna `130`. Em uma revisão no endpoint, a segunda interrupção espera até 30 segundos para o endpoint aceitar o cancelamento, para que nenhuma revisão continue rodando lá. Veja [resultados e códigos de saída](results.md) antes de tratar toda saída diferente de zero como erro interno.

## Próximos passos

[Entenda os resultados](results.md), [ajuste as verificações](profiles.md) ou [habilite revisão por IA](hosting.md).


## Capturas de tela

![Revisão offline real de alteração documental sintética; etapas de modelos são adiadas.](../assets/cli-review.png)

Revisão offline real de alteração documental sintética; etapas de modelos são adiadas. Dados demonstrativos · renderizador real do Rio · [Transcrição textual](../assets/cli-review.txt).

<!-- commands:start -->

<details>
<summary>Todas as opções dos comandos</summary>

## Referência de comandos

### `rio review`

| Argumento | Significado | Padrão / valores |
| --- | --- | --- |
| `--staged` | Seleciona somente alterações preparadas (staged) contra HEAD; conflita com --base. | `false` |
| `--base` | Compara os commits do HEAD com a base comum desta referência. | `—` |
| `--profile` | Seleciona perfil nomeado ou caminho YAML explícito. | `—` |
| `--format` | Escolhe formato de saída; valores suportados são listados. | `terminal, json, md, sarif` |
| `--offline` | Desativa rede do Rio; subprocessos não são isolados da rede. | `false` |
| `--no-color` | Desativa cores ANSI. | `false` |
| `--ascii` | Usa símbolos ASCII no terminal (também RIO_ASCII=1). | `false` |
| `--no-tui` | Usa saída contínua ou perguntas no terminal em vez da TUI. | `false` |
| `--show-pre-existing` | Inclui achados preexistentes da base na saída. | `false` |
| `--show-remembered` | Lista dispensas lembradas separadamente sem mudar política de saída. | `false` |
| `--pr` | Número do pull request do GitHub; exige endpoint e GitHub App instalado. | `—` |
| `--deep` | Usa preset deep; conflita com --preset. | `false` |
| `--preset` | Seleciona profundidade; exige endpoint online. | `quick, standard, deep` |
| `--fork` | Marca submissão local hospedada como fork; endpoint valida metadados de PR. | `false` |
| `--nightly` | Marca execução noturna de avaliação para gatilhos do conselho. | `false` |
| `--publish` | Solicita publicação conforme política hospedada; altera recursos remotos. | `false` |
| `--since-last` | Continua a linhagem da branch no endpoint. | `false` |
| `--reset-lineage` | Inicia nova geração da linhagem; exige --since-last. | `false` |
| `--help` | Mostra sintaxe e opções do comando. | `—` |

</details>

<!-- commands:end -->
