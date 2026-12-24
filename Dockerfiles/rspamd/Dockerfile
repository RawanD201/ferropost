FROM debian:trixie-slim

LABEL org.opencontainers.image.source="https://github.com/RawanD201/ferropost"

ARG DEBIAN_FRONTEND=noninteractive
# A newer minor version makes the build fail, so that it is looked at first.
ARG RSPAMD_VERSION=4.3
ENV LC_ALL=C

COPY rspamd.sh /rspamd.sh
COPY stop-supervisor.sh /stop-supervisor.sh
COPY rotate_log.sh /rotate_log.sh

ADD https://rspamd.com/apt-stable/gpg.key /usr/share/keyrings/rspamd.asc

# "upgrade": the base image can be older than Debian's security updates.
# Only what runs here is installed; GitHub publishes no image with a serious
# weakness that has a fix (.github/scan-image.sh).
# procps: pkill, for the log rotation
RUN chmod 644 /usr/share/keyrings/rspamd.asc \
	&& apt-get update && apt-get upgrade -y && apt-get install -y --no-install-recommends \
	ca-certificates \
	cron \
	procps \
	supervisor \
	tzdata \
	&& echo "deb [signed-by=/usr/share/keyrings/rspamd.asc] https://rspamd.com/apt-stable/ trixie main" > /etc/apt/sources.list.d/rspamd.list \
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
