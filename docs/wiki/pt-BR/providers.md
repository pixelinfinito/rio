# Escolha provedores e rotas de modelos

## Objetivo

Configurar um provedor de modelos suportado, uma API compatível própria ou uma rota do AI Gateway para revisões hospedadas.

## Pré-requisitos

- Endpoint online configurado e credenciais válidas do provedor.
- Trechos de código selecionados e evidências podem ser enviados aos provedores configurados.
- Autenticação do gateway e chaves de API dos provedores são configuradas separadamente.

## Passos

### Rotas integradas e de provedores padrão

Inspecione o perfil integrado do OpenRouter para ver como os aliases de modelos são definidos:

```sh
rio profile show rio/openrouter
```

- `rio/base` **não define rotas de modelos** — implantar um endpoint não adiciona modelos ao `rio/base`.
- `rio/openrouter` revisa com `openrouter/anthropic/claude-opus-5.5` (Anthropic Opus 5.5), verifica com `openrouter/openai/gpt-6.1-sol` (OpenAI GPT-6.1 Sol) e divide alterações maiores que um prompt em até oito partes.
- Após fornecer `OPENROUTER_API_KEY` na configuração, execute:

```sh
rio review --profile rio/openrouter --preset standard
```

Para usar rotas diretas da **Anthropic** (`anthropic/…`) ou **OpenAI** (`openai/…`) — ou outros modelos no OpenRouter — escolha-os com [`rio init`](hosting.md), `rio profile init` ou `rio profile models` (que escolhem rotas por um seletor de modelos pesquisável) ou substitua `models.default` e `models.verifier` em um perfil filho:

```yaml
version: 1
name: custom-models
extends: rio/openrouter
models:
  default: anthropic/claude-sonnet-5.5
  verifier: openai/gpt-6.1-sol
```

Valide qualquer perfil personalizado com `rio profile validate` antes de executar uma revisão.

### Endpoints personalizados compatíveis com OpenAI ou Anthropic

Registre seu próprio endpoint durante o `rio init`:

```sh
rio init --custom-provider my-api:openai:https://api.example.invalid/v1 --default-model custom-my-api/MODEL
```

Substitua a URL e o modelo de exemplo pelo seu serviço real:

- **Protocolo:** `openai` ou `anthropic`.
- **Chave de API:** forneça privadamente como `AI_GATEWAY_PROVIDER_KEY_<SLUG>` — transforme o slug em maiúsculas e troque hífens por sublinhados (para `my-api`, use `AI_GATEWAY_PROVIDER_KEY_MY_API`).
- **Rota no perfil:** referencie modelos como `custom-my-api/MODEL`.
- **Verificador separado:** passe `--verifier-model` para definir uma rota de verificação distinta. Quando um único votante decide uma hipótese (`voters: 1` ou `risk_voters: 1`), o verificador precisa resolver para um modelo diferente do revisor.

### Rotas `compat/` e `dynamic/` do AI Gateway

Rotas unificadas `compat/…` do AI Gateway e rotas `dynamic/ROUTE` configuradas também são suportadas. Metadados de provedores personalizados, preços opcionais e rotas dinâmicas ficam em `[deployment]` no `config.toml` do usuário, enquanto chaves permanecem no armazenamento de segredos. Veja os [exemplos de gateway na Cloudflare](../../cloudflare.md#custom-endpoints-through-ai-gateway) para campos específicos de protocolo.

## Resultados esperados

- `rio profile show` exibe os aliases e rotas de modelos resolvidos.
- Os relatórios incluem origem de uso e preços para cada chamada de provedor.
- Rotas ausentes ou falhas de autenticação aparecem explicitamente como trabalho falho ou adiado — nunca como verificação concluída.

## Solução de problemas

- **Erros de rota ou protocolo:** confira normalização do slug, protocolo (`openai` vs. `anthropic`), URL base e nome do modelo. Uma URL compatível com OpenAI não é automaticamente compatível com Anthropic. Nunca coloque credenciais na URL.
- **Chaves rotacionadas:** atualize o ambiente privado ou o armazenamento de segredos e execute `rio deploy` para atualizar os segredos do Worker.
- **Cache de prompts vs. cache do gateway:** cache de prompts do provedor é diferente do cache de respostas do gateway. A implantação mantém cache de respostas e logs de prompts do AI Gateway desativados. `[deployment.prompt]` controla sugestões de cache e layout estável de prompts; relatórios distinguem leituras/gravações de cache e preços indisponíveis. Veja [limites e contabilização](budgets.md) para interpretação.

## Próximos passos

[Limite o trabalho dos modelos](budgets.md) e [revise uma pequena alteração](review.md).
