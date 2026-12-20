PERFORMANCE

- Performance is a primary product requirement.
- Minimize CPU consumption.
- Minimize memory consumption.
- Minimize disk I/O.
- Minimize battery consumption.
- Maintain smooth and responsive interactions.
- Avoid unnecessary background processes.
- Avoid unnecessary network requests.
- Avoid unnecessary React rerenders.
- Avoid unbounded caches, queues and concurrency.
- Never block the main UI thread.
- Never load entire large datasets into frontend memory.
- Prefer incremental processing and lazy loading.
- Preserve permanent performance regression tests.
- Never weaken performance budgets to pass tests.

LIBRARIES

- Prefer existing mature open-source libraries.
- Verify commercial usage and redistribution rights.
- Review direct and transitive dependencies.
- Avoid unnecessary dependencies.
- Avoid abandoned or poorly maintained libraries.
- Do not implement complex algorithms from scratch when
  suitable production-grade libraries already exist.
- Record licensing obligations and required notices.

PRIVACY

- All user data must remain local.
- No analytics or telemetry.
- No remote fonts or CDN assets.
- No external AI services.
- No unnecessary filesystem permissions.
- No logging sensitive user content.
- No automatic uploading of files or diagnostic data.

DEVELOPMENT

- Every phase must include automated testing.
- Every phase must preserve backwards compatibility where
  applicable.
- Every phase must include a performance review.
- Every phase must include an architecture review.
- Never introduce fake production functionality.
- Never report unexecuted tests as successful.
- Never bypass failing tests.
- Never commit secrets, generated installers or user data.

GITHUB

- Always create a separate feature branch.
- Always raise a detailed pull request.
- Never push directly to main.
- Never automatically merge pull requests.
- Never change repository visibility.
- Never automatically publish releases.
- Never introduce paid infrastructure without authorization.
- Never trigger GitHub-hosted workflows without authorization.
- Keep routine development independent of GitHub Actions.
