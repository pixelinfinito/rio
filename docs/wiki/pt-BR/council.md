# Use o conselho independente

## Objetivo

Solicitar avaliações independentes de múltiplos fornecedores para achados ainda incertos após a verificação, preservando padrões rigorosos de evidência.

## Pré-requisitos

- Endpoint hospedado, adesão explícita de fornecedores, rotas/chaves de modelos e orçamento configurados.
- O conselho envia o pacote de evidências a cada fornecedor participante permitido.
- **Nota de status:** o conselho está implementado, mas as tarefas finais de aceitação A/B ao vivo continuam pendentes; sua existência não comprova melhoria de qualidade.

## Passos

### 1. Inspecione perfis com conselho habilitado

Inspecione `rio profile show rio/security` ou `rio profile show rio/critical`. O conselho fica habilitado nesses perfis e desativado em `rio/base`.

### 2. Habilite os fornecedores participantes

- O `rio init` interativo oferece seleção de fornecedores; passe `--no-council` para pular a etapa.
- Em configurações não interativas, repita `--council-vendor FORNECEDOR:FAMILIA:ROTA` para cada membro — por exemplo, `google:gemini:compat/google-ai-studio/MODEL` com um nome real de modelo.
- **Lista dupla de permissão:** tanto `council.vendors_allowed` no perfil quanto `COUNCIL_VENDORS` na implantação precisam permitir o fornecedor antes que o pacote de evidências seja montado ou enviado.
- Membros ainda marcados como placeholder aparecem como não configurados, nunca usados silenciosamente. Membros hospedados por você exigem um runner com capacidade de modelo anunciada.

## Resultados esperados

- **Gatilhos e papéis:** os gatilhos padrão cobrem achados plausíveis de alta severidade, divergência entre verificadores, alto risco, execuções profundas e execuções noturnas. Cinco papéis avaliam evidências idênticas de forma independente, com até duas rodadas e dois experimentos (mínimo padrão: três membros).
- **Regras de evidência:** um experimento que passa na base e falha na alteração pode reproduzir um achado; uma proteção demonstrada pode refutá-lo; casos não resolvidos permanecem `plausible`. Contagens de concordância e pesos aprendidos nunca promovem uma hipótese sem suporte.
- **Relatórios e auditoria:** os relatórios mostram decisão/nível, papéis, experimentos, notas, estados parciais ou excluídos e custo. Registros de auditoria identificam fornecedores, rotas e hashes dos pacotes sem gravar o conteúdo. Outros controles (`max_findings`, `timeout`, substituições de membros) estão na [referência de módulos e schemas](modules.md).

## Solução de problemas

- **Conselho parcial:** membros não configurados, excluídos ou expirados permanecem visíveis — um conselho parcial não é decisão unânime.
- **Membros ignorados:** verifique ambas as listas de permissão (`council.vendors_allowed` e `COUNCIL_VENDORS`), diversidade de famílias de modelos, orçamento restante e (em membros próprios) capacidade de modelo do runner.
- **Alegações de qualidade:** consulte o critério de aceitação A/B registrado antes de alegar melhoria de qualidade.

## Próximos passos

[Defina limites](budgets.md) e [interprete evidências](results.md).
