# API

The only implemented endpoint is `GET /api/v1/health`. It returns JSON fields `status` (`ok` or `degraded`) and `database` (`ok` or `error`). There is no authentication, OpenAPI description, or resource API yet. Do not expose this development service publicly.
