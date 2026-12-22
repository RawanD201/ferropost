FROM debian:trixie-slim

LABEL org.opencontainers.image.source="https://github.com/RawanD201/ferropost"

ARG DEBIAN_FRONTEND=noninteractive
# A newer minor version makes the build fail, so that it is looked at first.
ARG RSPAMD_VERSION=4.3
ENV LC_ALL=C

COPY rspamd.sh /rspamd.sh
COPY stop-supervisor.sh /stop-supervisor.sh
COPY rotate_log.sh /rotate_log.sh

RUN apt-get update && apt-get install -y --no-install-recommends \
	ca-certificates \
	cron \
	curl \
	bind9-dnsutils \
	gnupg \
	lua-cjson \
	netcat-traditional \
	procps \
	redis-tools \
	supervisor \
	tzdata \
	&& curl -fsSL https://rspamd.com/apt-stable/gpg.key | gpg --dearmor -o /usr/share/keyrings/rspamd.gpg \
	&& echo "deb [signed-by=/usr/share/keyrings/rspamd.gpg] https://rspamd.com/apt-stable/ trixie main" > /etc/apt/sources.list.d/rspamd.list \
	&& apt-get update \
	&& apt-get install -y --no-install-recommends "rspamd=${RSPAMD_VERSION}.*" \
	&& rm -rf /var/lib/apt/lists/* /tmp/* \
	&& mkdir -p /run/rspamd \
	&& chown _rspamd:_rspamd /run/rspamd \
	&& chmod +x /rspamd.sh /stop-supervisor.sh /rotate_log.sh

# After the package, whose folder it goes in
COPY sender.lua /etc/rspamd/lua.local.d/ferropost_sender.lua
COPY supervisord.conf /etc/supervisor/supervisord.conf

ENTRYPOINT ["/rspamd.sh"]

STOPSIGNAL SIGTERM

CMD ["/usr/bin/supervisord", "-c", "/etc/supervisor/supervisord.conf"]
