# Revise segurança com evidências

## Objetivo

Avaliar controles relevantes de segurança contra um catálogo padrão e ver claramente quais itens foram examinados e quais ficaram não avaliados.

## Pré-requisitos

- IA hospedada configurada para o agente de segurança (a detecção local de segredos funciona separadamente, sem endpoint).
- `rio/security` também habilita membros provisórios do conselho, que exigem adesão explícita de fornecedores para executar.
- Trechos de código selecionados e evidências podem ser enviados aos provedores de modelos configurados.

## Passos

### 1. Inspecione e execute o perfil de segurança

```sh
rio profile show rio/security
rio review --profile rio/security
```

- A etapa `rio/security` fica desativada em `rio/base`.
- O perfil integrado `rio/security` usa postura `thorough` e o catálogo `asvs-5.0`; a etapa também aceita `owasp-top10-2025` (são IDs integrados de catálogo, não caminhos arbitrários de arquivo).
- **Revisão de segurança com dois modelos:** `rio/security` declara o agente com `models: [default, second]`. Um perfil filho que define tanto `default` quanto `second` (idealmente de dois fornecedores diferentes) executa a revisão de segurança nos dois modelos e verifica os achados combinados uma vez; sem `second`, uma revisão executa em `default`.
- Ao personalizar `steps` em um perfil filho, preserve todas as etapas e dependências de verificação desejadas (listas substituem listas herdadas).

### 2. Leia o relatório de segurança com atenção

Examine os itens **avaliados**, **não avaliados** e **não aplicáveis** do catálogo. Um rastreamento explica origem, passos intermediários e destino — proteção ausente não significa automaticamente exploração reproduzida. Severidade e nível de evidência respondem perguntas diferentes.

## Resultados esperados

- **Política de falha dedicada:** segurança tem conjunto próprio de evidência e apresentação. `with.fail_on` na etapa `rio/security` considera por padrão achados `new` ou `worsened` de segurança com evidência `plausible` ou superior. Tanto a política de segurança quanto a geral podem reprovar a revisão antes dos limites de apresentação. Itens plausíveis continuam sendo riscos para avaliação humana; análise não é certificação.
- **Publicação de acompanhamento em PRs (`with.follow_up`, padrão `true`):** a revisão de um pull request não espera pela etapa de segurança. O que as outras etapas levantaram é verificado e publicado primeiro, o resumo informa que a revisão de segurança continua e a verificação `rio/review` fica em andamento. Quando a etapa de segurança termina, o Rio verifica seus achados, atualiza os mesmos comentários e conclui a verificação. Defina `with.follow_up: false` para a revisão aguardar a segurança antes de publicar. Revisões com QA sempre publicam uma única vez, ao final.
- **Orientações e limites de forks:** orientações dos responsáveis (`REVIEW.md`, etc.) apoiam a análise junto às evidências, mas não habilitam ferramentas nem ignoram limites ou políticas. Itens não avaliados registram limitações de tempo, evidência ou ferramentas e não devem ser lidos como aprovação de segurança. Em PRs de forks, a análise de segurança é somente estática.

## Solução de problemas

- **A etapa de segurança não executou ou falhou:** confira habilitação da etapa, rota de modelo (`default` / `second`), ID do catálogo (`asvs-5.0` ou `owasp-top10-2025`) e dependências de `verify`.
- **Avisos do conselho:** fornecedores ausentes afetam o conselho separadamente do agente de segurança.
- **Critérios de aceitação pendentes:** critérios de avaliação/aceitação continuam pendentes mesmo com testes de implementação aprovados; nunca substitua controles não avaliados por alegações de cobertura.

## Próximos passos

[Entenda o conselho](council.md), [ajuste a política](profiles.md) ou [inspecione os resultados](results.md).

## Capturas de tela

![Leia rastreamento e evidências do conselho juntos.](../assets/team-p1-security-council.png)

Leia rastreamento e evidências do conselho juntos. Dados demonstrativos · renderizador real do Rio · [Transcrição textual](../assets/team-p1-security-council.txt).
