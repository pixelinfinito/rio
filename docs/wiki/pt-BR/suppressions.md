# Aplique ou recuse propostas de supressão

## Objetivo

Transformar feedback repetido de irrelevância/estilo em uma mudança explícita e revisável de política.

## Pré-requisitos

Endpoint/token e repositório. Aplicar escreve `.rio/profiles/default.yaml`; recusar altera a proposta no endpoint. Examine as evidências antes.

## Passos

```sh
rio suppressions list --format json
rio suppressions apply PROPOSAL_ID
rio suppressions decline PROPOSAL_ID --note "continuar relatando esta regra"
```

Escolha **aplicar** ou **recusar** para um ID real de proposta:

- **Como surgem propostas:** por padrão, três dispensas compatíveis em 90 dias podem gerar uma proposta de supressão por regra/diretório. Uma proposta sozinha não suprime nada até ser aplicada.
- **Listagem:** `rio suppressions list` aceita `--status` com `proposed`, `applied` ou `declined`.
- **Aplicação segura:** `apply` exibe a entrada proposta e as evidências e pede confirmação (`y` prossegue; qualquer outra resposta retorna `1` sem alterações; `--yes` pula a confirmação). Se `.rio/profiles/default.yaml` ainda não existir, o Rio cria um estendendo `rio/base`. O arquivo é gravado e validado em um arquivo temporário vizinho antes de substituir o perfil, preservando os bytes originais em caso de falha de validação ou escrita. Versione o perfil atualizado com o código.

## Resultados esperados

- Entradas aplicadas aparecem em `suppress` no `.rio/profiles/default.yaml`, e o endpoint marca a proposta como `applied`.
- Recusar evita que a mesma entrada volte a ser proposta por 180 dias.
- Pressione `S` na TUI para inspecionar propostas; aplicar pela TUI também exige confirmação.

## Solução de problemas

- **ID de proposta vs. ID de achado:** IDs de propostas são diferentes dos IDs de achados; obtenha-os com `rio suppressions list`.
- **Códigos de saída:** falhas de uso, configuração ou validação geralmente retornam `2`; falhas de endpoint, repositório ou persistência retornam `3`.
- **Falha remota parcial:** se a gravação de `.rio/profiles/default.yaml` funcionar localmente mas a marcação no endpoint falhar, examine ambos antes de tentar novamente — erro remoto não garante que o arquivo local ficou intacto.
- **Política vs. correção:** supressão é uma decisão explícita de política, não evidência de que um defeito foi corrigido.

## Próximos passos

[Valide o perfil resultante](profiles.md) e [consulte o histórico](feedback.md).


## Capturas de tela

![Examine evidências antes de alterar o perfil.](../assets/team-p4-suppression-proposals.png)

Examine evidências antes de alterar o perfil. Dados demonstrativos · renderizador real do Rio · [Transcrição textual](../assets/team-p4-suppression-proposals.txt).

<!-- commands:start -->

<details>
<summary>Todas as opções dos comandos</summary>

## Referência de comandos

### `rio suppressions`

| Argumento | Significado | Padrão / valores |
| --- | --- | --- |
| `--help` | Mostra sintaxe e opções do comando. | `—` |
### `rio suppressions list`

| Argumento | Significado | Padrão / valores |
| --- | --- | --- |
| `--status` | Filtra estado pelos valores aceitos listados. | `proposed, applied, declined` |
| `--format` | Escolhe formato de saída; valores suportados são listados. | `terminal, json` |
| `--help` | Mostra sintaxe e opções do comando. | `—` |
### `rio suppressions apply`

| Argumento | Significado | Padrão / valores |
| --- | --- | --- |
| `<id>` | ID da proposta de supressão a inspecionar e aplicar. | `—` |
| `--yes` | Aplica proposta de supressão sem perguntar confirmação. | `false` |
| `--help` | Mostra sintaxe e opções do comando. | `—` |
### `rio suppressions decline`

| Argumento | Significado | Padrão / valores |
| --- | --- | --- |
| `<id>` | ID da proposta de supressão a recusar com uma explicação. | `—` |
| `--note` | Explicação para recusar esta proposta de supressão. | `—` |
| `--help` | Mostra sintaxe e opções do comando. | `—` |

</details>

<!-- commands:end -->
