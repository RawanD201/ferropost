import gmail from '@/assets/images/smtp/gmail.svg'
import mailgun from '@/assets/images/smtp/mailgun.svg'
import aws from '@/assets/images/smtp/aws-ses.svg'
import sendgrid from '@/assets/images/smtp/sendgrid.svg'
import localhost from '@/assets/images/smtp/localhost.svg'
import custom from '@/assets/images/smtp/custom.svg'

const logos: Record<string, string> = {
	Gmail: gmail,
	Mailgun: mailgun,
	'AWS SES': aws,
	SendGrid: sendgrid,
	local: localhost,
}

export const providerLogo = (name: string) => logos[name] ?? custom
