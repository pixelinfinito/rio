# Entenda achados e relatórios

## Objetivo

Separar problemas demonstrados, hipóteses e trabalho incompleto, e exportar relatórios em um formato que outra ferramenta possa consumir.

## Pré-requisitos

Um resultado de revisão completo ou parcial. Trate relatórios e caches como código-fonte: eles podem conter trechos de código e informações sensíveis do projeto.

## Passos

### 1. Leia a revisão na ordem certa

1. **Seleção e perfil:** confirme qual diff e qual política foram executados.
2. **Estado geral e verificações:** verifique se alguma verificação falhou, foi ignorada ou ficou adiada.
3. **Achados e evidências:** leia severidade e nível de evidência juntos antes de agir.
4. **Política e código de saída:** confira por que a revisão passou ou falhou.

### 2. Separe severidade de nível de evidência

A **severidade** descreve o impacto; o **nível de evidência** descreve a força da comprovação:

| Nível de evidência | Significado |
| --- | --- |
| `reproduced` | Comprovado por evidência de execução |
| `static_proven` | Comprovado por análise estática ou compilador |
| `plausible` | Hipótese que exige julgamento humano |
| `refuted` | Refutado durante a verificação |

Categorias (`defect`, `security`, `risk`, `ux`) e estados (`new`, `worsened`, `pre-existing`, `fixed`, `unclassified`) classificam ainda mais cada achado.

### 3. Exporte ou exiba achados ocultos

```sh
rio review --format json > report.json
rio review --format md > report.md
rio review --format sarif > rio.sarif
```

- `--show-pre-existing` exibe achados preexistentes que já estavam presentes na base antes da sua alteração.
- `--show-remembered` lista dispensas lembradas separadamente sem alterar a política de falha.

## Resultados esperados

### Formatos de saída

- **JSON (`--format json`):** gera um documento `rio-report-v1` com estado `complete`, `incomplete`, `partial`, `no_changes` ou `error`; o progresso vai para `stderr`. Erros de configuração e repositório após interpretar os argumentos também geram JSON (erros de sintaxe e segundo Ctrl-C são exceções).
- **Markdown (`--format md`):** gera um relatório legível; não gera relatório nas saídas `2` ou `3`.
- **SARIF (`--format sarif`):** gera SARIF 2.1.0; inclui erro de invocação e nenhum resultado nas saídas `2` ou `3`.

### Códigos de saída

| Saída da revisão | Significado |
| --- | --- |
| `0` | Sem falha de política; verificações opcionais podem ter sido ignoradas |
| `1` | Achado corresponde à política geral ou de segurança |
| `2` | Erro de uso, configuração ou perfil |
| `3` | Falha de repositório, interna ou de persistência |
| `4` | Trabalho incompleto ou cancelado, ou verificação obrigatória ignorada conforme a política |
| `5` | Publicação do PR falhou após revisão que passaria |
| `130` | Segunda interrupção (`Ctrl-C` / `SIGTERM`); sem documento final |

- Um achado que falha a política tem prioridade sobre a saída `4`.
- A política geral padrão falha em defeitos `new` ou `worsened` com evidência `static_proven` ou superior. Segurança possui política própria na etapa.
- O ID da revisão identifica as entradas; IDs únicos de execução identificam tentativas. Os registros ficam em `<cache>/<review-id>/runs/<run-id>/`.

## Solução de problemas

- **Nenhum achado com verificações ignoradas ou falhas:** isso significa informação incompleta, não aprovação garantida. Leia os motivos e execute [`rio doctor`](doctor.md).
- **Controlando a política de saída:** `fail_on.incomplete: false` muda o código de saída sem tornar a análise completa. Use `fail_on.required_checks` para falhar quando ferramentas essenciais não puderem executar.

## Próximos passos

[Ajuste a política](profiles.md), [use relatórios em CI](ci.md) ou [responda aos achados](feedback.md).
