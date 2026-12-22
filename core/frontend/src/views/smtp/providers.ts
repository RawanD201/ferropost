import gmail from '@/assets/images/smtp/gmail.svg'
import mailgun from '@/assets/images/smtp/mailgun.svg'
import aws from '@/assets/images/smtp/aws-ses.svg'
import sendgrid from '@/assets/images/smtp/sendgrid.svg'

const logos: Record<string, string> = {
	Gmail: gmail,
	Mailgun: mailgun,
	'AWS SES': aws,
	SendGrid: sendgrid,
}

// Undefined for this server's own mail and for other relays: they get an icon
export const providerLogo = (name: string): string | undefined => logos[name]
