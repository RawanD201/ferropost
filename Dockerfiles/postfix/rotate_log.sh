#!/bin/bash
echo " ---- $(date) START ----"

LOG_DIR="/var/log/mail"
LOG_FILE="${LOG_DIR}/mail.log"
DATE=$(date +%Y%m%d)
BACKUP_FILE="${LOG_DIR}/mail-${DATE}.log"

# Retention days
RETENTION_DAYS=${RETENTION_DAYS:-7}

# backup log
if [ -f "${LOG_FILE}" ]; then
  echo "Backup log: ${LOG_FILE}"
	# A second run on the same day must not overwrite the first one's file
	if [ -f "${BACKUP_FILE}" ]; then
		mv "${BACKUP_FILE}" "${LOG_DIR}/mail-${DATE}-$(date +%H%M%S).log"
	fi
	mv "${LOG_FILE}" "${BACKUP_FILE}"

  # Restart rsyslog
  if [ -f "/var/run/rsyslogd.pid" ]; then
      kill -HUP "$(cat /var/run/rsyslogd.pid)" >/dev/null 2>&1
      if [ $? -ne 0 ]; then
          echo "Restart rsyslogd"
          /usr/bin/supervisorctl restart rsyslog
      fi
  else
      /usr/bin/supervisorctl restart rsyslog
  fi

else
	echo "The log file does not exist: ${LOG_FILE}"
  echo ""
	exit 1
fi

# Compress older backup files. The newest stays as it is until the next run:
# the core may still have to read its last lines.
for OLD_LOG in "${LOG_DIR}"/mail-*.log; do
  if [ -f "${OLD_LOG}" ] && [ "${OLD_LOG}" != "${BACKUP_FILE}" ]; then
    echo "Compressing: ${OLD_LOG}"
    gzip -f "${OLD_LOG}"
  fi
done

# Clean up expiration logs
echo "Cleaning up expiration logs:"
find "${LOG_DIR}" -name "mail-*.log.gz" -type f -mtime +${RETENTION_DAYS} -print -delete

echo " ---- $(date) END ----"
echo ""

# 10MB in bytes
SIZE_THRESHOLD=$((10 * 1024 * 1024))
TARGET_LOG="${LOG_DIR}/rotate_log.log"
GZIP_LOG="${LOG_DIR}/rotate_log-${DATE}.log"
# Check whether the target log file exceeds 10 m, if so, compress
if [ -f "${TARGET_LOG}" ]; then
    FILE_SIZE=$(stat -c %s "${TARGET_LOG}")
    
    if [ ${FILE_SIZE} -gt ${SIZE_THRESHOLD} ]; then
        echo "Log file ${TARGET_LOG} exceeds 10M, compress..."
        mv "${TARGET_LOG}" "${GZIP_LOG}"
        gzip "${GZIP_LOG}"
    fi
fi
find "${LOG_DIR}" -name "rotate_log-*.gz" -type f -mtime +${RETENTION_DAYS} -delete
