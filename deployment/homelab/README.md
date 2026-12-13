# Recall on the homelab (CT 102 `apps`)

- Stack: `/opt/apps/recall` (also `/opt/stacks/recall`), registered in `/etc/homelab/stacks.json`.
- Secrets: `/opt/apps/recall/.env` (root-only). Generated on the host, never committed.
- HTTPS: Tailscale Serve, tailnet only: `https://<apps tailnet name>:8443 -> 127.0.0.1:3021`.
  Passkeys are bound to that origin (`RECALL_PUBLIC_ORIGIN`).
- Network: CT 102 has used up Docker's automatic subnets, so the stack pins `10.213.0.0/24`.
- Images are built off the host, which keeps Rust build caches off the nearly full `local-lvm` pool.

## Update

```sh
TAG=$(git rev-parse --short HEAD)-$(date +%Y%m%d%H%M)
for t in api worker web; do docker buildx build --platform linux/amd64 --target $t -t recall-$t:$TAG --load .; done
docker save recall-api:$TAG recall-worker:$TAG recall-web:$TAG \
  | ssh root@<proxmox> 'pct exec 102 -- docker load'
# On CT 102: set the three recall-* images in docker-compose.override.yml to the new tag, then
stackctl check recall && stackctl apply recall api worker web
```

The API and the worker apply migrations at startup.

## First sign-in

Read `RECALL_ENROLL_TOKEN` from `.env` on CT 102. Open the site on a tailnet device, enter the token and create the passkey. Then clear the token in `.env` and run `stackctl apply recall api`.
