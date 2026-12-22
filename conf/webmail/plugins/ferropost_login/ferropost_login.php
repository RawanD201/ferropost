<?php

/**
 * Tells the core about each failed sign-in, which blocks clients that try too
 * many passwords. The status does not: only the plain login page answers 401.
 * The core removes the header, so visitors never see it.
 */
class ferropost_login extends rcube_plugin
{
    #[\Override]
    public function init()
    {
        $this->add_hook('authenticate', [$this, 'authenticate']);
        $this->add_hook('login_failed', [$this, 'login_failed']);
    }

    /**
     * The login page sends a plain form, the only kind the core looks into.
     */
    public function authenticate($args)
    {
        if (stripos($_SERVER['CONTENT_TYPE'] ?? '', 'application/x-www-form-urlencoded') !== 0) {
            $args['valid'] = false;
        }

        return $args;
    }

    public function login_failed($args)
    {
        // Any other code: refused before the password was checked, or the
        // mail server did not answer.
        if ($args['code'] !== null) {
            header('X-Ferropost-Login: unchecked');
            return $args;
        }

        $pass = rcube_utils::get_input_string('_pass', rcube_utils::INPUT_POST, true);
        $attempt = hash('sha256', strtolower($args['user']) . "\0" . $pass);
        header("X-Ferropost-Login: failed {$attempt}");

        return $args;
    }
}
