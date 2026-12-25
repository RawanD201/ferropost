// The page unsubscribe_new.html: leaves the one list the link names.
const jwt = new URLSearchParams(window.location.search).get('jwt');

function showError(message) {
    const box = document.getElementById('error');
    box.textContent = message;
    box.hidden = false;
}

// The group's own page, if its settings name one. Only the server's answer
// is trusted for this, never this page's address.
function nextPage(redirectUrl) {
    try {
        const url = new URL(redirectUrl);
        if (url.protocol === 'https:' || url.protocol === 'http:') {
            return url.href;
        }
    } catch (e) {
        // Not set, or not a full URL
    }
    return 'unsubscribe_success.html';
}

window.onload = function () {
    if (!jwt) {
        showError(pageText('incomplete'));
        document.getElementById('unsubscribe-btn').disabled = true;
    }
};

// Browsers close only pages that a script opened
function keepSubscription() {
    window.close();
    document.getElementById('question').hidden = true;
    document.getElementById('kept').hidden = false;
}

function confirmUnsubscribe() {
    if (!jwt) {
        showError(pageText('incomplete'));
        return;
    }

    const button = document.getElementById('unsubscribe-btn');
    button.disabled = true;

    fetch('api/unsubscribe_new?lang=' + pageLanguage, {
        method: 'POST',
        headers: {
            'Content-Type': 'application/json',
        },
        body: JSON.stringify({ jwt: jwt }),
    })
        .then(response => response.json())
        .then(res => {
            if (res.success) {
                window.location.href = nextPage(res.data && res.data.redirect_url);
            } else {
                showError(res.msg || pageText('notUnsubscribed'));
            }
        })
        .catch(() => {
            showError(pageText('notUnsubscribed'));
        })
        .finally(() => {
            button.disabled = false;
        });
}

document.getElementById('unsubscribe-btn').addEventListener('click', confirmUnsubscribe);
document.getElementById('keep-btn').addEventListener('click', keepSubscription);
