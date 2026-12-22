// SPDX-License-Identifier: GPL-2.0-only
/*
 * pulse_acer: lets Pulse make the same firmware calls on Linux that it makes on Windows.
 *
 * Acer's Nitro and Predator laptops have one ACPI-WMI interface for fans, sensors, power
 * modes and keyboard lighting. The kernel's own acer-wmi driver covers part of it, on the
 * models it knows. This module adds /dev/pulse-acer, which passes a short list of those
 * calls (below) to the firmware and hands back its answer. It works next to acer-wmi and
 * replaces nothing: acer-wmi keeps its hotkeys, sensors and power modes.
 *
 * Only the calls in pulse_allowed() get through; anything else is refused here.
 * The device belongs to the "pulse-acer" group (packaging/linux/60-pulse-acer.rules).
 */
#include <linux/acpi.h>
#include <linux/fs.h>
#include <linux/miscdevice.h>
#include <linux/module.h>
#include <linux/mutex.h>
#include <linux/uaccess.h>
#include <linux/wmi.h>

#define ACER_GAMING_GUID "7A4DDFE7-5B5D-40B4-8595-4408E0CC7F56"

/* the same layout as Call in src/hw/linux.rs */
struct pulse_call {
	__u32 method;
	__u32 in_len;	/* 4, 8 or 16 */
	__u8 in[16];
	__u32 out_len;	/* set by the driver */
	__u8 out[64];	/* set by the driver */
};

#define PULSE_CALL _IOWR('P', 1, struct pulse_call)

static DEFINE_MUTEX(pulse_lock);

static bool pulse_allowed(const struct pulse_call *c)
{
	switch (c->method) {
	case 5:		/* read sensors and what the laptop has */
	case 7:		/* read a keyboard zone's colour */
	case 15:	/* read the fan mode */
	case 17:	/* read a fan's set speed */
	case 21:	/* read the keyboard effect */
	case 23:	/* read a setting (power mode) */
		return c->in_len == 4;
	case 6:		/* set a keyboard zone's colour */
	case 14:	/* set the fan mode */
	case 16:	/* set a fan's speed */
		return c->in_len == 8;
	case 20:	/* set the keyboard effect */
		return c->in_len == 16;
	case 22:	/* set a setting: the power mode (0x0B) only */
		return c->in_len == 8 && c->in[0] == 0x0B;
	default:
		return false;
	}
}

static long pulse_ioctl(struct file *file, unsigned int cmd, unsigned long arg)
{
	struct pulse_call call;
	struct acpi_buffer input, output = { ACPI_ALLOCATE_BUFFER, NULL };
	union acpi_object *obj;
	acpi_status status;
	size_t n;

	if (cmd != PULSE_CALL)
		return -ENOTTY;
	if (copy_from_user(&call, (void __user *)arg, sizeof(call)))
		return -EFAULT;
	if (!pulse_allowed(&call))
		return -EPERM;

	input.length = call.in_len;
	input.pointer = call.in;
	mutex_lock(&pulse_lock);
	status = wmi_evaluate_method(ACER_GAMING_GUID, 0, call.method, &input, &output);
	mutex_unlock(&pulse_lock);
	if (ACPI_FAILURE(status))
		return -EIO;

	memset(call.out, 0, sizeof(call.out));
	call.out_len = 0;
	obj = output.pointer;
	if (obj && obj->type == ACPI_TYPE_BUFFER) {
		n = min_t(size_t, obj->buffer.length, sizeof(call.out));
		memcpy(call.out, obj->buffer.pointer, n);
		call.out_len = n;
	} else if (obj && obj->type == ACPI_TYPE_INTEGER) {
		__le64 v = cpu_to_le64(obj->integer.value);

		memcpy(call.out, &v, sizeof(v));
		call.out_len = sizeof(v);
	}
	kfree(output.pointer);
	return copy_to_user((void __user *)arg, &call, sizeof(call)) ? -EFAULT : 0;
}

static const struct file_operations pulse_fops = {
	.owner = THIS_MODULE,
	.unlocked_ioctl = pulse_ioctl,
};

static struct miscdevice pulse_dev = {
	.minor = MISC_DYNAMIC_MINOR,
	.name = "pulse-acer",
	.fops = &pulse_fops,
	.mode = 0600,
};

static int __init pulse_init(void)
{
	if (!wmi_has_guid(ACER_GAMING_GUID))
		return -ENODEV;
	return misc_register(&pulse_dev);
}

static void __exit pulse_exit(void)
{
	misc_deregister(&pulse_dev);
}

module_init(pulse_init);
module_exit(pulse_exit);

MODULE_DESCRIPTION("Acer gaming laptop firmware calls for Pulse");
MODULE_AUTHOR("Pulse contributors");
MODULE_LICENSE("GPL");
MODULE_VERSION("1.0");
MODULE_ALIAS("wmi:" ACER_GAMING_GUID);
