<?php
    $config['product_name'] = 'Ferropost';
    $config['mime_types'] = '/var/roundcube/config/mime.types';
    $config['plugins'] = array('password','userinfo','newmail_notifier','emoticons','zipdownload','managesieve');
    // Reports failed sign-ins to the core (docker-compose.yml mounts it).
    if (is_readable('/var/www/html/plugins/ferropost_login/ferropost_login.php')) {
        $config['plugins'][] = 'ferropost_login';
    }

    // Dovecot and Postfix take passwords only over TLS. Their certificate is
    // for the public host name, never for the names on the Docker network.
    $internal_tls = array('ssl' => array('verify_peer' => false, 'verify_peer_name' => false, 'allow_self_signed' => true));
    $config['imap_host'] = 'tls://dovecot:143';
    $config['imap_conn_options'] = $internal_tls;
    $config['smtp_host'] = 'tls://postfix:25';
    $config['smtp_conn_options'] = $internal_tls;

    // Automatic replies, under Settings > Out of Office. Only those: other filters
    // are hidden, and Dovecot refuses to forward mail.
    $config['managesieve_host'] = 'tls://dovecot:4190';
    $config['managesieve_conn_options'] = $internal_tls;
    $config['managesieve_vacation'] = 2;
    $config['managesieve_vacation_interval'] = 1;
    $config['managesieve_vacation_addresses_init'] = true;
    $config['managesieve_raw_editor'] = false;
    $config['managesieve_disabled_actions'] = array('redirect');

    // The hash format of the core ({SHA512-CRYPT}$6$...), and its reversible
    // copy (hex of base64), which it signs in to Postfix with.
    $config['password_algorithm'] = 'sha512-crypt';
    $config['password_algorithm_prefix'] = '{SHA512-CRYPT}';
    $config['password_query'] = "update mailbox set password = %P, password_encode = encode(convert_to(replace(encode(convert_to(%p, 'UTF8'), 'base64'), chr(10), ''), 'UTF8'), 'hex') where username = %u";
