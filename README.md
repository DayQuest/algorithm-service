# Algorithm Service

Scores videos from their stats and selects a personalized order for the DayQuest "For You" feed.

## Local development (DayQuest PostgreSQL stack)

This local branch targets the **PostgreSQL** schema used by `backend/development` (`video_schema`, `user_schema`), not the old MySQL monolith.

1. Copy the local env template and fill it from `backend/stack.env`:

   ```bash
   cp stack.env.example stack.env
   # DATABASE_CONNECTION_URL=postgres://<user>:<password>@postgres:5432/dayquest?sslmode=disable
   # JWT_SECRET must match backend/stack.env
   ```

2. Build and run it on the shared Docker network:

   ```bash
   docker compose --env-file stack.env up -d --build
   ```

   The service is then available at `http://<host>:8000`.

3. Or run it directly on the host (Postgres must be published on `localhost:5432`):

   ```bash
   set -a; . ../backend/stack.env; set +a
   export DATABASE_CONNECTION_URL="postgres://${SPRING_DATASOURCE_USERNAME}:${SPRING_DATASOURCE_PASSWORD}@127.0.0.1:5432/dayquest?sslmode=disable"
   export HOST_IP=0.0.0.0 SERVER_PORT=8000 INTERNAL_SECRET=local-internal-secret RUST_LOG=info
   cargo run
   ```

The API contract is unchanged:

- `POST /nextVideos` with `Authorization: Bearer <jwt>` and `{"userId":"<uuid>","count":10}`
- `POST /scoreVideo`, `POST /scoreVideoPersonalized`
- Internal config endpoints `/getConfig` and `/setConfig` require `Authorization: Bearer <INTERNAL_SECRET>`

CORS is enabled for local browser calls; production still fronts the service with Nginx.
