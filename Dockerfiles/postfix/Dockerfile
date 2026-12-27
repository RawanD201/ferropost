FROM debian:trixie-slim

LABEL org.opencontainers.image.source="https://github.com/RawanD201/ferropost"

ARG DEBIAN_FRONTEND=noninteractive
ENV LC_ALL=C

RUN dpkg-divert --local --rename --add /sbin/initctl \
	&& dpkg-divert --local --rename --add /usr/bin/ischroot \
	&& ln -sf /bin/true /sbin/initctl \
	&& ln -sf /bin/true /usr/bin/ischroot

## Copy postfix file
COPY postfix.sh /postfix.sh
COPY stop-supervisor.sh /stop-supervisor.sh
COPY rotate_log.sh /rotate_log.sh
COPY header_checks /header_checks

# "upgrade": the base image can be older than Debian's security updates.
# Only what runs here is installed; GitHub publishes no image with a serious
# weakness that has a fix (.github/scan-image.sh).
# libsasl2-modules: signing in to relays
RUN groupadd -g 102 postfix \
  && groupadd -g 103 postdrop \
  && useradd -g postfix -u 101 -d /var/spool/postfix -s /usr/sbin/nologin postfix \
  && apt-get update && apt-get upgrade -y && apt-get install -y --no-install-recommends \
	ca-certificates \
	libsasl2-modules \
	postfix \
	postfix-pgsql \
	postfix-pcre \
	supervisor \
	rsyslog \
	tzdata \
	cron \
	&& rm -rf /var/lib/apt/lists/* /tmp/* /var/tmp/* \
	&& chmod +x /postfix.sh /stop-supervisor.sh /rotate_log.sh

## Copy the supervisord configuration file

COPY supervisord.conf /etc/supervisor/supervisord.conf

# EXPOSE 25 465 587

CMD ["/usr/bin/supervisord", "-c", "/etc/supervisor/supervisord.conf"]
