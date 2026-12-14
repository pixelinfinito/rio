# Adicione revisão por IA: conecte ou implante

Hospede o backend do Rio na sua conta Cloudflare ou conecte ao endpoint da equipe para acrescentar revisores de IA e verificação independente às revisões pela CLI. As [verificações locais](review.md) funcionam sem essa configuração.

## Objetivo

Adicionar revisão por modelos e verificação independente usando infraestrutura na sua própria conta.

## Pré-requisitos

- **Para conectar a um endpoint existente:** URL do endpoint e token de API.
- **Para implantar seu próprio endpoint:** Rio, CLI `cf` da Cloudflare autenticado (ou `CLOUDFLARE_API_TOKEN`), serviços elegíveis de Cloudflare Workers, D1, R2, Queues e Containers, e chave de API de um provedor de modelos.
- **Requisitos de Docker por runner:** a implantação com Cloudflare Sandbox exige Docker rodando na máquina de implantação para copiar a imagem pareada ao seu registro. A implantação com runner próprio não exige Docker na máquina de implantação, mas exige no host do runner.
- Recursos da Cloudflare e chamadas de modelos podem gerar custos nas suas contas.

## Passos

### Conecte ao endpoint da equipe

Forneça o token pela entrada padrão do seu gerenciador de segredos — nunca coloque o token na URL nem nos argumentos do shell:

```sh
rio init --endpoint https://SEU-ENDPOINT --token-stdin
rio doctor
```

### Implante seu próprio endpoint

```sh
cf auth login
# Forneça OPENROUTER_API_KEY (ou outra chave de provedor) pelo ambiente privado.
rio init
rio review --profile rio/openrouter --preset standard
```

- `rio init` permite escolher conta, prefixo dos recursos, runner e provedor de modelos, provisionando Worker, Workflows, D1, R2, fila, AI Gateway e Sandbox opcional.
- O bundle do Worker vem embutido no Rio: não exige checkout, `npm` nem compilação com Wrangler. Use `--no-tui` para perguntas no terminal.
- Inspecione o plano offline sem alterações com `rio deploy --dry-run`.
- Para um runner Docker operado por você, passe `rio init --runner self-hosted --account ACCOUNT_ID`.

### Teste um sandbox warm menor

A Cloudflare cobra pela memória alocada ao contêiner. Para testar 6 GiB com as mesmas quatro CPUs, adicione `warm_sandbox_percent = 0` à seção `[deployment]` existente no `config.toml` do usuário e execute `rio deploy`. Isso cria uma aplicação separada sem tráfego. A conta precisa ter acesso ao agendamento por Durable Object e à preparação de imagens da Cloudflare.

Defina `warm_sandbox_percent = 5` e implante novamente para selecionar 5% das novas revisões elegíveis. Cada árvore pode ter até 30.000 caminhos e 448 MiB. As revisões selecionadas podem reutilizar os arquivos extraídos enquanto o contêiner estiver em execução. Buscas, leituras simples e comandos curtos com `python3 -c` para inspecionar arquivos JSON ou TOML podem usar o contêiner menor. No contêiner menor, cada inspeção em Python pode usar até 1,5 GiB de espaço de endereçamento e não pode criar processos filhos nem threads. Uma compilação, um script ou outro comando não reconhecido transfere a revisão para 12 GiB e pode exigir outra transferência dos arquivos. Compare os gastos com memória, a duração das revisões e a cobertura das verificações antes de aumentar o tráfego.

Para interromper novas atribuições, volte o valor para zero e execute `rio deploy` com uma versão da CLI compatível com a migração v2. Mesmo com o valor zero, a implantação precisa da imagem do runner fixada por digest no registro da Cloudflare e do serviço de preparação de imagens em funcionamento. Se a preparação falhar, a porcentagem anterior continua em vigor. Mantenha as duas aplicações disponíveis até que as revisões em andamento terminem. Consulte os limites e o monitoramento no [guia de contêineres warm](../../cloudflare.md#optional-smaller-warm-containers).

### Escolha os modelos de revisão e verificação

Durante a configuração, o Rio pergunta quais modelos revisam e verificam:

- Na interface interativa, ajuste os campos `reviews` e `verifies` abaixo do provedor (`--no-tui` pergunta por ambos). Cada um começa no padrão do provedor e aceita a sintaxe de rota dos perfis (`PROVEDOR/MODELO`).
- Em configurações por script, passe `--default-model` e `--verifier-model`.
- A configuração grava essas rotas no perfil padrão que cria e não sobrescreve um perfil existente sem confirmação. Mude as rotas depois com `rio profile models` (atualiza apenas `models.default` e `models.verifier`; acrescente `--global` para o perfil padrão pessoal).
- Dentro de um repositório Git em que um gateway global já está configurado, `rio init` assume por padrão a configuração do repositório (`.rio/profiles/default.yaml`). Passe `--repo` para inicializar somente o repositório (sem sondar `cf` nem `docker`) ou `--global` para abrir direto a configuração do gateway.
- `rio/base` não define modelos, então implantar o endpoint sozinho não transforma `rio/base` em perfil de IA. Veja [provedores](providers.md) para rotas personalizadas.

### Inicie um runner próprio

Em um host Linux confiável com Docker, obtenha o código da versão correspondente do Rio e forneça `RIO_RUNNER_SECRET` (o `RUNNER_SECRET` do endpoint) pelo ambiente privado. A tag `local` abaixo identifica a imagem compilada desse código; não é uma versão distribuída:

```sh
docker build -f worker/Dockerfile -t rio-runner:local .
RIO_ENDPOINT_URL=https://rio.YOUR-SUBDOMAIN.workers.dev \
  cargo run --locked -p rio-runner -- serve --image rio-runner:local
```

Mantenha esse processo de consulta ativo no seu gerenciador de serviços e mantenha versões pareadas de runner, CLI e Worker. Veja a [referência de runner próprio](../../cloudflare.md#self-hosted-runner) para o contrato exato de execução. Não monte o socket Docker, o workspace do host nem credenciais nos contêineres de análise; dedique o host Docker à execução de código de projetos não confiáveis.

## Resultados esperados

- As escolhas ficam em `[deployment]` no `config.toml` do usuário; identificadores de conta e recursos nunca são gravados no repositório do projeto.
- As credenciais usam o chaveiro do sistema por padrão. Em servidores sem interface, passe `--credential-store file` para selecionar explicitamente arquivos privados.
- Use `--from CONFIG` para reutilizar escolhas e `rio deploy` para atualizar/reutilizar recursos ou retomar etapas interrompidas.

## Solução de problemas

- **Erros da Cloudflare:** confira o perfil/conta do `cf` e os serviços Workers, D1, R2, Queues e Containers habilitados.
- **Erros de Docker no Sandbox:** verifique se o Docker está rodando localmente para a transferência da imagem; runner próprio não exige Docker na máquina de implantação.
- **Chaveiro bloqueado ou indisponível:** desbloqueie o chaveiro do sistema ou escolha explicitamente `--credential-store file`.
- **Rotacionar chaves de provedores:** atualize o ambiente privado ou o `--secrets-file` (JSON privado — nunca versione no repositório) e execute `rio deploy` novamente.

## Próximos passos

[Defina limites](budgets.md), [configure provedores](providers.md) ou [conecte o GitHub](github.md).


## Capturas de tela

![Escolha implantação ou conexão a endpoint existente.](../assets/init-i1-choose-mode.png)

Escolha implantação ou conexão a endpoint existente. Dados demonstrativos · renderizador real do Rio · [Transcrição textual](../assets/init-i1-choose-mode.txt).

![A implantação mostra etapa atual e alterações de recursos.](../assets/init-i3-deploying.png)

A implantação mostra etapa atual e alterações de recursos. Dados demonstrativos · renderizador real do Rio · [Transcrição textual](../assets/init-i3-deploying.txt).

<!-- commands:start -->

<details>
<summary>Todas as opções dos comandos</summary>

## Referência de comandos

### `rio init`

| Argumento | Significado | Padrão / valores |
| --- | --- | --- |
| `--endpoint` | Conecta este endpoint em vez de provisionar infraestrutura. | `—` |
| `--token-stdin` | Lê token do endpoint pela entrada padrão; exige --endpoint. | `false` |
| `--repo` | Inicializa apenas o `.rio/profiles/default.yaml` deste repositório sem alterar a configuração global nem verificar `cf`/`docker`. | `false` |
| `--global` | Abre diretamente a configuração global do gateway independentemente do estado do repositório. | `false` |
| `--github-app` | Registra o GitHub App após implantação. | `false` |
| `--github-org` | Registra o App sob esta organização. | `—` |
| `--replace-private-key` | Lê PEM do GitHub App e atualiza o segredo no endpoint. | `—` |
| `--no-tui` | Usa perguntas no terminal em vez da tela interativa de configuração. | `false` |
| `--from` | Reutiliza escolhas de um arquivo pessoal de configuração. | `—` |
| `--account` | ID da conta Cloudflare para implantação. | `—` |
| `--name` | Prefixo de nomes dos recursos Cloudflare desta implantação. | `—` |
| `--cf-profile` | Seleciona o perfil de autenticação cf. | `—` |
| `--runner` | Escolhe Cloudflare Sandbox ou execução em runner próprio. | `sandbox, self-hosted` |
| `--runner-image` | Usa esta imagem pareada do runner. | `—` |
| `--workers-subdomain` | Seleciona subdomínio workers.dev da conta. | `—` |
| `--credential-store` | Escolhe chaveiro do sistema ou arquivos privados explícitos. | `keychain, file` |
| `--secrets-file` | Lê credenciais de JSON privado; não versione o arquivo. | `—` |
| `--custom-provider` | Registra SLUG:PROTOCOLO:URL_BASE; chaves são fornecidas privadamente. | `—` |
| `--default-model` | Rota padrão de modelo do perfil gerado. | `—` |
| `--verifier-model` | Seleciona a rota de modelo do verificador. | `—` |
| `--dry-run` | Mostra plano de implantação sem alterar credenciais ou conta. | `false` |
| `--council-vendor` | Adere a fornecedor do conselho como FORNECEDOR:FAMILIA:ROTA; repetível. | `—` |
| `--no-council` | Pula configuração opcional do conselho. | `false` |
| `--help` | Mostra sintaxe e opções do comando. | `—` |
### `rio deploy`

| Argumento | Significado | Padrão / valores |
| --- | --- | --- |
| `--from` | Reutiliza escolhas de um arquivo pessoal de configuração. | `—` |
| `--account` | ID da conta Cloudflare para implantação. | `—` |
| `--name` | Prefixo de nomes dos recursos Cloudflare desta implantação. | `—` |
| `--cf-profile` | Seleciona o perfil de autenticação cf. | `—` |
| `--runner` | Escolhe Cloudflare Sandbox ou execução em runner próprio. | `sandbox, self-hosted` |
| `--runner-image` | Usa esta imagem pareada do runner. | `—` |
| `--workers-subdomain` | Seleciona subdomínio workers.dev da conta. | `—` |
| `--credential-store` | Escolhe chaveiro do sistema ou arquivos privados explícitos. | `keychain, file` |
| `--secrets-file` | Lê credenciais de JSON privado; não versione o arquivo. | `—` |
| `--custom-provider` | Registra SLUG:PROTOCOLO:URL_BASE; chaves são fornecidas privadamente. | `—` |
| `--default-model` | Rota padrão de modelo do perfil gerado. | `—` |
| `--verifier-model` | Seleciona a rota de modelo do verificador. | `—` |
| `--dry-run` | Mostra plano de implantação sem alterar credenciais ou conta. | `false` |
| `--council-vendor` | Adere a fornecedor do conselho como FORNECEDOR:FAMILIA:ROTA; repetível. | `—` |
| `--no-council` | Pula configuração opcional do conselho. | `false` |
| `--help` | Mostra sintaxe e opções do comando. | `—` |

</details>

<!-- commands:end -->
