# Responda aos achados e acompanhe o histórico

## Objetivo

Explicar o destino de um achado e evitar revisões repetitivas sem perder evidências de regressões.

## Pré-requisitos

Endpoint online, token e repositório. Linhagens de branch exigem uma branch ativa, não HEAD destacado. Feedback altera o estado no endpoint; não muda regras do perfil nem suprime código automaticamente.

## Passos

```sh
rio review --since-last
rio findings --status dismissed --format json
rio feedback 8c1e4a9b --dismiss intentional --note "comportamento documentado"
```

Substitua `8c1e4a9b` por um ID real exibido (pelo menos oito caracteres identificando um único achado). O autor vem de `git config user.email` quando definido.

### Escolha um motivo de dispensa

| Motivo | Quando usar | Lembrado em código inalterado? |
| --- | --- | --- |
| `fixed` | Após corrigir o problema | Não — se voltar, é sinalizado como regressão |
| `wrong` | Quando o diagnóstico está incorreto | Não — uma recorrência cita sua resposta anterior |
| `intentional` | Comportamento esperado/documentado (explique em `--note`) | Sim, enquanto o símbolo envolvido não mudar |
| `irrelevant` | O achado não se aplica aqui | Sim, enquanto o símbolo envolvido não mudar |
| `style` | Preferência de estilo | Sim, enquanto o símbolo envolvido não mudar |

### Acompanhe linhagens de branch

- `--since-last` continua a linhagem de revisão da branch mantida pelo endpoint.
- `--reset-lineage` (exige `--since-last`) inicia deliberadamente uma nova geração de linhagem.
- Perder o cache local não reinicia rodadas; a URL normalizada do `origin` e o nome da branch identificam a linhagem, preservando-a após rebases.
- Depois do limite de rodadas, itens não resolvidos são resumidos para reconsideração, enquanto o relatório e a política de falha continuam considerando os achados.

## Resultados esperados

- Dispensas lembradas (`intentional`, `irrelevant`, `style`) permanecem silenciosas enquanto o símbolo envolvido não mudar; passe `--show-remembered` para listá-las sem alterar a política de saída.
- `rio findings` filtra por estado (`open`, `fixed`, `dismissed`), `--rule` ou `--since` (data RFC3339). Pressione `F` na TUI para abrir o histórico de achados.
- `rio feedback` retorna `0` ao registrar, `2` para entradas inválidas ou endpoint/token ausente e `3` para IDs rejeitados, ausentes ou ambíguos (ambiguidade lista os candidatos).

## Solução de problemas

- **ID de achado curto ou ambíguo:** forneça um prefixo mais longo (mínimo de 8 caracteres) até corresponder a um único achado.
- **Erros no endpoint:** resolva conectividade ou credenciais em vez de alterar a política local de revisão.
- **Comentários em PRs do GitHub:** `/rio dismiss ID MOTIVO [nota]` exige permissão de colaborador/mantenedor autorizado e um achado pertencente à linhagem daquele PR.

## Próximos passos

[Examine propostas de supressão](suppressions.md) quando repetições irrelevantes/de estilo indicarem necessidade de ajuste da política.


## Capturas de tela

![Inspecione respostas anteriores e ciclo do achado.](../assets/team-p3-finding-history.png)

Inspecione respostas anteriores e ciclo do achado. Dados demonstrativos · renderizador real do Rio · [Transcrição textual](../assets/team-p3-finding-history.txt).

<!-- commands:start -->

<details>
<summary>Todas as opções dos comandos</summary>

## Referência de comandos

### `rio feedback`

| Argumento | Significado | Padrão / valores |
| --- | --- | --- |
| `<id>` | Prefixo inequívoco do ID do achado, com no mínimo 8 caracteres. | `—` |
| `--dismiss` | Registra resposta fixed, wrong, intentional, irrelevant ou style. | `—` |
| `--note` | Explicação a anexar à resposta sobre o achado. | `—` |
| `--help` | Mostra sintaxe e opções do comando. | `—` |
### `rio findings`

| Argumento | Significado | Padrão / valores |
| --- | --- | --- |
| `--status` | Filtra estado pelos valores aceitos listados. | `open, fixed, dismissed` |
| `--rule` | Filtra achados pelo ID da regra. | `—` |
| `--since` | Filtra atualizações nesta data RFC3339 ou posteriores. | `—` |
| `--format` | Escolhe formato de saída; valores suportados são listados. | `terminal, json` |
| `--help` | Mostra sintaxe e opções do comando. | `—` |

</details>

<!-- commands:end -->
