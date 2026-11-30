# Ajuste verificações com perfis

## Objetivo

Alterar o comportamento da revisão de forma deliberada e validar antes de executar ferramentas ou modelos.

## Pré-requisitos

Um projeto e a política desejada. A política do repositório fica em `.rio/profiles/default.yaml`; padrões pessoais ficam em `profiles/` no diretório de configuração do usuário. Credenciais e limites da máquina pertencem à [configuração pessoal](configuration.md).

## Passos

### Inspecione perfis integrados e locais

```sh
rio profile list
rio profile show rio/base
rio profile show strict --raw
rio profile validate
```

A resolução padrão busca `.rio/profiles/default.yaml` (repositório), depois `profiles/default.yaml` pessoal e, por fim, `rio/base`. Perfis nomeados (`rio review --profile strict`) são buscados no repositório, no diretório pessoal e nos perfis integrados; caminhos explícitos de arquivo também funcionam.

| Perfil integrado | Finalidade |
| --- | --- |
| `rio/base` | Verificações determinísticas locais e grafo de impacto; sem rotas de modelos; `publish: never` |
| `rio/openrouter` | Revisão por IA hospedada com padrões do OpenRouter (revisor Anthropic Opus 5.5, verificador OpenAI GPT-6.1 Sol) |
| `rio/security` | Catálogo de segurança thorough (`asvs-5.0`) e gatilhos do conselho habilitados (estenda com seus `models` e `budget`) |
| `rio/critical` | Estende `rio/security` com limites maiores do conselho e falha nas categorias `defect` e `security` |
| `rio/qa` | Habilita a etapa de QA no navegador (`rio/qa`) com limites de tokens e tempo de QA |

### Crie ou atualize um perfil do repositório

```sh
rio profile init                                   # grava .rio/profiles/default.yaml (seletor interativo de modelos)
rio profile init --default-model PROVEDOR/MODELO --verifier-model PROVEDOR/MODELO --no-tui
rio profile models --default-model PROVEDOR/MODELO --verifier-model PROVEDOR/MODELO
```

`rio profile init` grava um perfil `version: 1` válido que estende `rio/base` (ou `--extends`) com os `models.default` e `models.verifier` escolhidos; recusa sobrescrever um arquivo existente (saída `2`) sem `--force`. `rio profile models` atualiza depois somente essas duas rotas de modelos, preservando `suppress`, `fail_on` e todo o resto; acrescente `--global` para atualizar o perfil padrão pessoal.

### Exija ferramentas essenciais

Salve como `.rio/profiles/default.yaml`:

```yaml
version: 1
name: strict
extends: rio/base
fail_on:
  required_checks: [typecheck, lint]
```

Valide com `rio profile validate`. Ferramentas obrigatórias ausentes passam a falhar a política, em vez de serem apenas verificações opcionais ignoradas.

### Desative cobertura em um fluxo local pequeno

Mapas são combinados entre `extends`, mas **listas substituem toda a lista herdada**. Este pipeline local completo mantém intencionalmente apenas `prepare`, `checks`, `graph` e `report`:

```yaml
version: 1
name: local-quick
extends: rio/base
steps:
  - id: prepare
    uses: rio/prepare
    with: {exclude: ['generated/**']}
  - id: checks
    uses: rio/checks
    needs: [prepare]
    with: {coverage: false}
  - id: graph
    uses: rio/graph
    needs: [prepare]
  - id: report
    uses: rio/report
    needs: [checks, graph]
```

Para um perfil hospedado, parta da saída de `rio profile show` do perfil pai e preserve todas as etapas de modelos e verificação desejadas. Não copie somente `checks` supondo que as demais continuarão presentes.

## Resultados esperados

`rio profile show` mostra a herança aplicada e as versões dos módulos fixadas. `rio profile validate` retorna `0` quando válido e `2` com caminhos YAML nos erros; pode avisar que etapas de modelos serão adiadas localmente sem rejeitar um perfil válido.

Principais opções de política:

- **`fail_on.incomplete: false`** muda o código de saída para execuções incompletas sem ocultar o estado incompleto.
- **`suppress`** aceita entradas por caminho, regra ou achado exato para excluir da política.
- **`publish`** controla a publicação em PRs do GitHub: `never`, `ask` ou `auto`.
- **`posture`** ajusta evidência, severidade e quantidade dos agentes: `critical-only`, `balanced` ou `thorough`.
- **`max_defects`** (padrão `10` em `balanced`) limita somente os achados que o verificador deixou `plausible`: achados `static_proven` ou `reproduced` sempre aparecem, um achado `plausible` sem apoio de nenhum voto concluído é retido, e uma revisão em partes soma metade do limite para cada parte após a primeira.
- **`rio/prepare` `exclude` vs. `omit`:** `exclude` deixa globs fora do diff revisado, mas ferramentas e verificações ainda podem lê-los; `omit` os remove das duas árvores antes de tudo, de modo que nunca são enviados, compilados nem contados no limite de 1,5 GiB do snapshot. Omita apenas arquivos que nenhuma verificação usa (por exemplo `design/exports/**`) e mantenha dependências vendorizadas necessárias a compilações offline.

Veja [limites](budgets.md) para tetos de recursos e a [referência de módulos e schemas](modules.md) para todas as opções e chaves.

## Solução de problemas

- **Erros de validação:** módulos desconhecidos, ciclos em `extends` ou `needs` e opções desconhecidas falham na validação com caminhos YAML.
- **Etapas ausentes inesperadamente:** listas substituem listas herdadas, enquanto mapas vazios preservam valores do pai. Caminhos relativos em `extends` são resolvidos a partir do arquivo que os declara. Sempre inspecione `rio profile show` antes de executar.
- **Supressões:** suprimir um achado o remove da política; não corrige o código subjacente.

## Próximos passos

[Consulte módulos e campos](modules.md), [defina limites de modelos](budgets.md) ou [use propostas de supressão](suppressions.md).


## Capturas de tela

![Examine o perfil base resolvido antes de substituir etapas.](../assets/cli-profile.png)

Examine o perfil base resolvido antes de substituir etapas. Dados demonstrativos · renderizador real do Rio · [Transcrição textual](../assets/cli-profile.txt).

<!-- commands:start -->

<details>
<summary>Todas as opções dos comandos</summary>

## Referência de comandos

### `rio profile`

| Argumento | Significado | Padrão / valores |
| --- | --- | --- |
| `--help` | Mostra sintaxe e opções do comando. | `—` |
### `rio profile list`

| Argumento | Significado | Padrão / valores |
| --- | --- | --- |
| `--help` | Mostra sintaxe e opções do comando. | `—` |
### `rio profile show`

| Argumento | Significado | Padrão / valores |
| --- | --- | --- |
| `<reference>` | Nome do perfil ou caminho YAML a inspecionar. | `—` |
| `--raw` | Mostra perfil original sem resolver herança. | `false` |
| `--help` | Mostra sintaxe e opções do comando. | `—` |
### `rio profile validate`

| Argumento | Significado | Padrão / valores |
| --- | --- | --- |
| `<reference>` | Nome do perfil ou caminho YAML a validar; omita para validar o perfil padrão. | `—` |
| `--help` | Mostra sintaxe e opções do comando. | `—` |
### `rio profile init`

| Argumento | Significado | Padrão / valores |
| --- | --- | --- |
| `--name` | Nome do perfil a gravar em `.rio/profiles/<name>.yaml`. | `default` |
| `--output` | Caminho explícito de saída para o arquivo YAML do perfil gerado. | `—` |
| `--extends` | Perfil base que o perfil gerado estende. | `rio/base` |
| `--default-model` | Rota padrão de modelo do perfil gerado. | `—` |
| `--verifier-model` | Seleciona a rota de modelo do verificador. | `—` |
| `--posture` | Postura de revisão opcional (`balanced`, `critical-only` ou `thorough`). | `—` |
| `--force` | Sobrescreve o arquivo de perfil de destino se ele já existir. | `false` |
| `--no-tui` | Usa perguntas no terminal em vez do seletor interativo de modelos na TUI. | `false` |
| `--help` | Mostra sintaxe e opções do comando. | `—` |
### `rio profile models`

| Argumento | Significado | Padrão / valores |
| --- | --- | --- |
| `--global` | Atualiza o perfil padrão pessoal no diretório de configuração do usuário em vez do perfil do repositório. | `false` |
| `--profile` | Seleciona perfil nomeado ou caminho YAML explícito. | `—` |
| `--default-model` | Rota padrão de modelo do perfil gerado. | `—` |
| `--verifier-model` | Seleciona a rota de modelo do verificador. | `—` |
| `--no-tui` | Usa perguntas no terminal em vez do seletor interativo de modelos na TUI. | `false` |
| `--help` | Mostra sintaxe e opções do comando. | `—` |

</details>

<!-- commands:end -->
