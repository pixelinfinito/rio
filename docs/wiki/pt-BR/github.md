# Revise pull requests com a equipe

**Revisões automáticas:** após instalado, o GitHub App revisa eventos elegíveis de abertura e push em PRs. **Sob demanda pelo terminal:** execute `rio review --pr 123` para revisar um PR específico. Ambos usam seu endpoint e a política de publicação do repositório.

## Objetivo

Executar revisões hospedadas de PRs e publicar achados no GitHub conforme uma política explícita do repositório.

## Pré-requisitos

- Endpoint configurado, rotas de modelos e runner adequado (PRs de forks exigem runner próprio).
- GitHub App instalado no repositório de origem (`origin`).
- A publicação escreve comentários e check runs no GitHub.

## Passos

### 1. Registre e instale o GitHub App

1. Execute `rio init --github-app` após ou junto da implantação (passe `--github-org ORG` para propriedade sob uma organização).
2. Conclua o registro por manifesto do GitHub e instale o App nos repositórios desejados.
3. Execute `rio doctor` para verificar a compatibilidade de protocolo com o endpoint e a instalação do App.
4. Versione o perfil padrão (`.rio/profiles/default.yaml`) na branch padrão/base com rotas de modelos e `publish: ask`, `auto` ou `never`.
5. Teste uma revisão sob demanda com `rio review --pr 123` (substituindo pelo número real do PR). Com `ask`, inspecione a prévia e confirme — ou passe `--publish` deliberadamente em automações.

### 2. Entenda gatilhos, cancelamento e preparação

- **Política pela base comum:** o Rio lê a política da base comum do PR, impedindo que a alteração revisada conceda a si mesma permissão de publicação. `rio/base` usa `publish: never` e não define modelos.
- **Substituição por novo push (webhooks):** eventos de abertura e push disparam revisões automáticas. Se um novo push chegar enquanto uma revisão automática (por webhook) de um commit anterior ainda estiver em andamento, essa revisão anterior é cancelada, não publica mais nada e conclui o check run como neutro (`Review superseded by a newer push`). Revisões iniciadas manualmente com `rio review --pr` ou `/rio review` nunca são canceladas dessa forma.
- **Comandos em comentários do PR:** mantenedores autorizados podem comentar `/rio review` para solicitar nova rodada e reiniciar a linhagem, ou `/rio dismiss ID MOTIVO [nota]` para dispensar um achado.
- **Tempo de preparação:** a preparação do PR (download dos commits, snapshot e grafo de impacto) tem limite padrão de `15m` antes de iniciar a revisão. Repositórios grandes podem aumentar esse valor no perfil da base comum com `budget: { prepare: 30m }` (`1m` a `60m`).

## Resultados esperados

### Modos de publicação

| Valor de `publish` | Comportamento |
| --- | --- |
| `auto` | Publica achados elegíveis nas linhas, um comentário de resumo e um check run neutro `rio/review` |
| `ask` | Publica o check run e aguarda confirmação explícita de publicação |
| `never` | Não publica comentários nem check runs |

- Publicação em forks também exige autorização de mantenedor.
- Rodadas seguintes atualizam comentários identificados existentes e resolvem discussões de achados corrigidos ou dispensados.

### Permissões e bloqueio de merge

- O App solicita leitura de conteúdo, escrita de PRs/verificações e leitura de metadados (além de leitura de membros da organização quando aplicável).
- Um token restrito de escrita de conteúdo é criado apenas para cada mutação GraphQL de resolver/reabrir discussão e revogado imediatamente em seguida. Tokens nunca são entregues ao contêiner de análise.
- Os check runs do App são **neutros** — use [CI](ci.md) quando quiser bloqueio de merge orientado à política.

## Solução de problemas

- **Falhas de publicação (saída `5`):** saída `5` indica falha na publicação após uma revisão que passaria. Inspecione `report.publication` para motivos, contagens e URLs, e confira comentários existentes antes de tentar novamente.
- **Verificações ignoradas em snapshots hospedados:** a execução hospedada não instala dependências do projeto; dependências ausentes fazem verificações serem ignoradas.
- **Rotação de segredos e chaves:** execute `rio doctor --rotate` para rotacionar o segredo do webhook. Execute `rio init --replace-private-key ARQUIVO.pem` para instalar uma nova chave privada do App e confirme o funcionamento antes de excluir a antiga no GitHub.
- **Instalação ausente ou divergência de protocolo:** avisos de instalação incluem a URL de instalação; divergências de protocolo exigem atualizar CLI e Worker juntos.

## Próximos passos

[Responda aos achados](feedback.md), [gerencie supressões](suppressions.md) ou [integre CI](ci.md).

## Capturas de tela


![Examine o que será publicado antes de confirmar.](../assets/team-p2-publish-preview.png)

Examine o que será publicado antes de confirmar. Dados demonstrativos · renderizador real do Rio · [Transcrição textual](../assets/team-p2-publish-preview.txt).
