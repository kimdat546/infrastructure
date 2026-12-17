# Disabled workflow templates

No workflow is installed under .github/workflows in Phase 1. Future templates should first be stored here as inert text, reviewed for secrets, permissions, cost, trigger, timeout and cleanup, then explicitly enabled by owner approval. Use read-only defaults; pin actions to reviewed commit SHAs. No automatic deployment, scheduled job, remote shell, or self-hosted runner. Workflow dispatch availability through the chat integration is not verified.
