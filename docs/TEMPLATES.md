# Server templates

Templates are reusable Docker server profiles. They store a name and description, Docker image, startup command, default environment, port mappings, resource defaults, and supported version labels. The server creation dialog applies a template and lets the operator adjust its values before provisioning. The selected template ID is stored with the server.

The node uses a cached image when available and pulls it from its registry when missing, which is the current image-based installation flow. The daemon does not run arbitrary host-side install scripts, and private registry credentials are not configured by this project; use images available to the node's Docker Engine.

Administrators can manage templates through the authenticated REST API:

- `GET /api/v1/templates` lists and exports profiles.
- `POST /api/v1/templates` imports/creates one profile.
- `PUT /api/v1/templates/{template_id}` updates a profile.
- `DELETE /api/v1/templates/{template_id}` removes a custom profile. Built-in profiles are protected.

The JSON representation returned by GET can be used as the body of POST or PUT. Server environment values and mappings are validated with the same rules as server creation.
