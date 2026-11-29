# Ajuste verificações com perfis

## Objetivo

Alterar o comportamento da revisão de forma deliberada e validar antes de executar ferramentas ou modelos.

## Pré-requisitos

Um projeto e a política desejada. A política do repositório fica em `.rio/profiles/default.yaml`; padrões pessoais ficam em `profiles/` no diretório de configuração do usuário. Credenciais e limites da máquina pertencem à [configuração pessoal](configuration.md).

## Passos

```sh
rio profile list
rio profile show rio/base
rio profile show strict --raw
rio profile validate
```

O padrão é escolhido no repositório, depois no diretório pessoal e, por fim, em `rio/base`. Perfis nomeados são buscados no repositório/diretório pessoal/integrados; caminhos explícitos também funcionam. `rio review --profile strict` seleciona um perfil nomeado.

### Exija ferramentas essenciais

Salve como `.rio/profiles/default.yaml`:

```yaml
version: 1
name: strict
extends: rio/base
fail_on:
  required_checks: [typecheck, lint]
```

Valide com `rio profile validate`. Ferramentas obrigatórias ausentes passam a afetar a política, em vez de serem apenas verificações opcionais ignoradas.

### Desative cobertura em um fluxo local pequeno

Mapas são combinados, mas **listas substituem toda a lista herdada**. Este pipeline local completo mantém intencionalmente apenas prepare/checks/graph/report:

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

Para um perfil hospedado, parta das etapas resolvidas e preserve as etapas de modelos/verificação desejadas. Não copie somente checks supondo que as demais continuarão presentes.

## Resultados esperados

`rio profile show` mostra a herança aplicada e as versões dos módulos fixadas. A validação retorna 0 quando válida e 2 com caminhos YAML nos erros. Ela pode avisar que etapas de modelos serão adiadas localmente sem rejeitar um perfil válido.

`fail_on.incomplete: false` muda a política de saída por análise incompleta; `suppress` aceita caminho/regra/ID exato; `publish` controla never/ask/auto. A postura ajusta evidência/severidade/quantidade dos agentes: critical-only, balanced ou thorough. `max_defects` (10 em balanced) limita só os achados que o verificador deixou plausíveis: um achado provado ou reproduzido sempre aparece, um plausível que nenhum voto concluído apoiou é retido, e uma alteração revisada em partes ganha metade do limite a mais para cada parte após a primeira. [Limites](budgets.md) controla recursos; a [referência de módulos](modules.md) explica opções de etapas. Os campos gerados do schema documentam as chaves suportadas.

`rio/prepare` aceita dois tipos de glob de caminho. `exclude` deixa os caminhos fora da alteração revisada, mas ferramentas e verificações ainda podem lê-los. `omit` os remove das duas árvores antes de tudo: não são enviados, compilados nem revisados e não contam para o limite de 1,5 GiB do snapshot. Omita só o que nenhuma verificação usa, como exportações grandes de design (`design/exports/**`); mantenha dependências vendorizadas que uma compilação offline lê.

## Solução de problemas

Módulos desconhecidos, ciclos em `extends` ou `needs` e opções inválidas impedem a validação. Listas substituem, mapas vazios preservam os valores do pai e caminhos relativos de pais são resolvidos a partir do arquivo que os declara. Examine o YAML resolvido antes de executar. Suprimir remove achados da política; não corrige o código.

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
