FROM debian:trixie-slim

LABEL org.opencontainers.image.source="https://github.com/RawanD201/ferropost"

ARG DEBIAN_FRONTEND=noninteractive
ENV LC_ALL=C

## Copy file
COPY stop-supervisor.sh /stop-supervisor.sh
COPY dovecot.sh /dovecot.sh
COPY rotate_log.sh /rotate_log.sh

# "upgrade": the base image can be older than Debian's security updates.
# Only what runs here is installed; GitHub publishes no image with a serious
# weakness that has a fix (.github/scan-image.sh).
# curl: spam training and automatic replies
RUN apt-get update && apt-get upgrade -y && apt-get install -y --no-install-recommends \
	dovecot-core \
	dovecot-pop3d \
	dovecot-imapd \
	dovecot-lmtpd \
	dovecot-pgsql \
	dovecot-sieve \
	dovecot-managesieved \
	ca-certificates \
	curl \
	supervisor \
	rsyslog \
	tzdata \
	cron \
	&& rm -rf /var/lib/apt/lists/* /tmp/* /var/tmp/* \
	&& mkdir -p /usr/lib/dovecot/sieve \
	&& chmod +x /stop-supervisor.sh /dovecot.sh /rotate_log.sh


## Copy the supervisord configuration file
COPY supervisord.conf /etc/supervisor/supervisord.conf

COPY spam-to-folder.sieve /usr/lib/dovecot/sieve/spam-to-folder.sieve
COPY report-spam.sieve /usr/lib/dovecot/sieve/report-spam.sieve
COPY report-ham.sieve /usr/lib/dovecot/sieve/report-ham.sieve
COPY sa-learn-spam.sh /usr/lib/dovecot/sieve/sa-learn-spam.sh
COPY sa-learn-ham.sh /usr/lib/dovecot/sieve/sa-learn-ham.sh
COPY send-reply.sh /usr/lib/dovecot/send-reply.sh
RUN chmod 755 /usr/lib/dovecot/send-reply.sh

ENTRYPOINT ["/dovecot.sh"]
# EXPOSE 110 143 993 995

CMD ["/usr/bin/supervisord", "-c", "/etc/supervisor/supervisord.conf"]
