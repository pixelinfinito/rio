# Entenda dados, cache e modo offline

## Objetivo

Saber onde código-fonte e evidências são armazenados ou enviados e escolher ajustes de retenção de cache adequados ao projeto.

## Pré-requisitos

Acesso à configuração pessoal (`config.toml`) e clareza se a execução é local ou em um endpoint hospedado. Proteja os arquivos de cache com o mesmo cuidado dedicado ao código-fonte.

## Passos

### 1. Inspecione e ajuste a retenção do cache

Execute `rio doctor --format json` para inspecionar o caminho efetivo do cache, o espaço livre e os limites de retenção:

- **Padrões:** `.rio/cache`, idade máxima `30d`, tamanho máximo `5GiB`, saída bruta das ferramentas retida.
- **Personalizar:** altere `cache.dir`, `max_age`, `max_size` ou `retain_raw_output` no `config.toml` do usuário, ou use as variáveis `RIO_CACHE_*` correspondentes.

### 2. Entenda o que fica local vs. o que sai da sua máquina

- **Conteúdo do cache local:** snapshots imutáveis, árvores extraídas, perfis, achados, trechos do grafo e saídas redigidas. Cada ferramenta executa em sua própria cópia descartável para nunca alterar snapshots em cache. Dependências podem ser vinculadas à instalação da worktree, e execuções concorrentes usam travas com diretórios separados.
- **Auditoria de dependências:** a auditoria de dependências alteradas envia nomes, versões e ecossistemas dos pacotes ao OSV, salvo quando `--offline` está ativo.
- **Revisões hospedadas com IA:** envia snapshots selecionados de base e alteração ao seu endpoint. Rotas de modelos configuradas e fornecedores permitidos do conselho recebem contexto e evidências limitados. Snapshots de código podem conter segredos mesmo com a saída bruta redigida.

## Resultados esperados

- **Permissões e limites:** no Unix, diretórios e arquivos usam `0700`/`0600`; no Windows herdam as ACLs do diretório pai. Fluxos brutos preservam início e fim limitados a `16 MiB` cada.
- **Retenção:** `retain_raw_output = false` evita salvar novos fluxos brutos sem apagar snapshots ou registros existentes. Regras de idade, tamanho e alcance limpam entradas elegíveis protegendo referências ativas.
- **Modo offline (`--offline`):** desativa requisições de rede do próprio Rio, mas **não** isola linters, plugins ou testes do projeto da rede. Para bloquear todo tráfego, use isolamento externo ou desative verificações com subprocessos deliberadamente. Opções exclusivas do endpoint falham no modo offline em vez de mudarem de significado silenciosamente.

## Solução de problemas

- **Disco cheio:** confira o caminho efetivo e execuções ativas no `rio doctor`, depois ajuste a retenção ou remova caches não utilizados deliberadamente. Desinstalar o Rio não busca caches nos repositórios.
- **Cache local de linhagem ausente:** cópias locais ausentes da linhagem são recuperadas do endpoint em vez de reiniciar as rodadas.
- **Cache de hipóteses de agentes:** hipóteses em cache evitam geração repetida para contexto idêntico, mas a verificação continua executando. Definir `cache: false` em `rio/agents` desativa apenas o cache de hipóteses.

## Próximos passos

[Altere ajustes pessoais](configuration.md), [gerencie evidências QA](qa-evidence.md) ou [revise localmente](review.md).
