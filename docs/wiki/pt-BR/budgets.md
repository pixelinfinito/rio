# Ajuste profundidade, tempo e uso de modelos

## Objetivo

Escolher a profundidade da revisão e limitar tempo, tokens e agentes sem tratar uma execução incompleta como resultado limpo.

## Pré-requisitos

Presets exigem endpoint online configurado. Inspecione o perfil resolvido (`rio profile show`) e os preços atuais do provedor antes de aumentar limites.

## Passos

### 1. Escolha um preset de revisão

| Comando | Postura | Modo de orçamento | Indicado para |
| --- | --- | --- | --- |
| `rio review --preset quick` | `critical-only` | `fast` | Checagens rápidas em edições pequenas |
| `rio review --preset standard` | `balanced` | `fast` | Revisões cotidianas de branches e PRs |
| `rio review --preset deep` *(ou `--deep`)* | `thorough` | `deep` | Alterações de maior risco que pedem análise profunda |

`--deep` é um atalho para `--preset deep` e conflita com `--preset`. Valores explícitos de evidência ou quantidade definidos no perfil mantêm prioridade sobre os padrões do preset.

### 2. Limite tempo, tokens e agentes no perfil

```yaml
version: 1
name: bounded
extends: rio/base
budget:
  fast:
    wall_time: 5m
    tokens: 100000
    verify_tokens: 20000
    agents_max: 3
```

Salve como perfil, execute `rio profile validate CAMINHO` e inspecione com `rio profile show CAMINHO`. Este exemplo altera limites; não adiciona modelos de provedores.

Principais campos de orçamento (veja a [referência de módulos e schemas](modules.md) para todos os campos):

- **`tokens`** — teto total de tokens da revisão somando agentes e votantes.
- **`verify_tokens`** — cota combinada de cada votante nos dois turnos de verificação.
- **`wall_time`** — tempo limite total de relógio para a revisão.
- **`agents_max`** — máximo de agentes executados na revisão.
- **`budget.prepare`** — tempo que uma revisão hospedada de pull request pode levar sendo preparada antes de começar (`1m` a `60m`, padrão `15m`).
- **`budget.fast.qa` / `budget.deep.qa`** — limites aninhados para tempo total de QA, por célula, reexecução, tokens e bytes de evidências.

## Resultados esperados

- Relatórios expõem uso de tokens, leituras/gravações de cache, origem dos preços e trabalho incompleto. Custo ausente **não** significa custo zero.
- Orçamentos são tetos máximos, não gasto esperado. O schema não possui `cost_usd`: controle tempo, tokens e agentes, e acompanhe o custo medido nos relatórios.
- **Padrões de `rio/openrouter`:** permite `12.000.000` de tokens e `40m` por revisão nos dois modos para comportar alterações grandes revisadas em até oito partes (a maioria das revisões usa bem menos, mas as maiores podem passar de meia hora). Como seu verificador é um modelo diferente do revisor, um voto examina cada risco (`verify.risk_voters: 1`); restaure o painel completo com `risk_voters: 3` em um perfil filho (necessário quando um só modelo faz ambos).
- **Padrões de `rio/qa`:** `500.000` tokens de revisão e `60.000` por votante no modo `fast`; `1.000.000` e `120.000` no modo `deep`. Capturas de tela consomem tokens de visão. Consulte sempre `rio profile show` na versão instalada.

## Solução de problemas

- **Orçamento esgotado:** confira quais etapas ou células foram canceladas antes de aumentar os limites.
- **Pausa local de QA:** pausar a fila local de QA não pausa o relógio do orçamento.
- **Chamadas falhas de provedor:** chamadas com uso desconhecido podem manter reservas de tokens.
- **Cache de agentes:** hipóteses reaproveitadas continuam sendo verificadas; desativar o cache de hipóteses não desativa todos os caches.
- **Conselho:** membros, rodadas e experimentos do conselho executam sob limites próprios.

## Próximos passos

[Escolha provedores](providers.md), [ajuste perfis](profiles.md) ou [entenda o conselho](council.md).
