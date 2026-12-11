// Interithm Remote Support: simplified customer home screen.
// Interithm modification of RustDesk (AGPL-3.0). See INTERITHM.md.
//
// Shown only in the customer edition (built-in option `interithm-edition`
// = `customer`, set by src/interithm.rs). The remote-desktop engine and the
// incoming-connection approval window are unchanged.

import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_hbb/common.dart';
import 'package:flutter_hbb/models/platform_model.dart';

const Color kInterithmBlue = Color(0xFF1A9AD6);

bool? _isInterithmCustomer;

bool get isInterithmCustomer {
  _isInterithmCustomer ??=
      bind.mainGetBuildinOption(key: 'interithm-edition') == 'customer';
  return _isInterithmCustomer!;
}

/// Widgets for the top of the home page's left pane in the customer edition.
List<Widget> buildInterithmCustomerChildren(BuildContext context) {
  final textColor = Theme.of(context).textTheme.titleLarge?.color;
  final muted = textColor?.withOpacity(0.6);
  final businessName =
      bind.mainGetLocalOption(key: 'interithm-business-name').trim();
  final phone = bind.mainGetBuildinOption(key: 'interithm-support-phone');
  final email = bind.mainGetBuildinOption(key: 'interithm-support-email');
  final serverId = gFFI.serverModel.serverId;

  return [
    // Logo
    Padding(
      padding: const EdgeInsets.fromLTRB(24, 20, 24, 4),
      child: Image.asset('assets/interithm_wordmark.png',
          height: 34,
          fit: BoxFit.contain,
          errorBuilder: (_, __, ___) => loadIcon(40)),
    ),
    Text('Remote Support',
        style: TextStyle(
            fontSize: 15, fontWeight: FontWeight.w600, color: muted)),
    if (businessName.isNotEmpty)
      Padding(
        padding: const EdgeInsets.only(top: 6),
        child: Text(businessName,
            textAlign: TextAlign.center,
            style: TextStyle(fontSize: 13, color: textColor)),
      ),

    // Support ID card
    Container(
      margin: const EdgeInsets.fromLTRB(16, 16, 16, 8),
      padding: const EdgeInsets.fromLTRB(16, 12, 8, 12),
      decoration: BoxDecoration(
        borderRadius: BorderRadius.circular(10),
        border: Border.all(color: kInterithmBlue.withOpacity(0.35)),
        color: kInterithmBlue.withOpacity(0.06),
      ),
      child: Row(
        children: [
          Expanded(
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                Text('Your support ID',
                    style: TextStyle(fontSize: 12, color: muted)),
                const SizedBox(height: 4),
                ValueListenableBuilder<TextEditingValue>(
                  valueListenable: serverId,
                  builder: (_, v, __) => SelectableText(v.text,
                      style: const TextStyle(
                          fontSize: 24,
                          fontWeight: FontWeight.w600,
                          letterSpacing: 1)),
                ),
              ],
            ),
          ),
          Tooltip(
            message: 'Copy ID',
            child: IconButton(
              icon: const Icon(Icons.copy_rounded, color: kInterithmBlue),
              onPressed: () {
                final id = serverId.text.replaceAll(' ', '');
                Clipboard.setData(ClipboardData(text: id));
                showToast('Copied');
              },
            ),
          ),
        ],
      ),
    ),

    // How to get support
    Padding(
      padding: const EdgeInsets.fromLTRB(20, 8, 20, 4),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          Text('How to get support',
              style: TextStyle(
                  fontSize: 13, fontWeight: FontWeight.w600, color: textColor)),
          const SizedBox(height: 6),
          _step('1', 'Call Interithm Support.', muted),
          _step('2', 'Tell us your support ID shown above.', muted),
          _step('3', 'Click Accept when asked, so we can help you.', muted),
          const SizedBox(height: 6),
          Text(
              'Nobody can see or control this computer until you click Accept. '
              'You can end support at any time.',
              style: TextStyle(fontSize: 11.5, color: muted)),
        ],
      ),
    ),

    // Contact
    if (phone.isNotEmpty || email.isNotEmpty)
      Padding(
        padding: const EdgeInsets.fromLTRB(20, 10, 20, 4),
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.start,
          children: [
            if (phone.isNotEmpty) _contact(Icons.phone_outlined, phone, muted),
            if (email.isNotEmpty) _contact(Icons.mail_outline, email, muted),
          ],
        ),
      ),
  ];
}

Widget _step(String n, String text, Color? color) => Padding(
      padding: const EdgeInsets.only(bottom: 4),
      child: Row(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          Container(
            width: 18,
            height: 18,
            alignment: Alignment.center,
            margin: const EdgeInsets.only(right: 8, top: 1),
            decoration: const BoxDecoration(
                color: kInterithmBlue, shape: BoxShape.circle),
            child: Text(n,
                style: const TextStyle(
                    color: Colors.white,
                    fontSize: 11,
                    fontWeight: FontWeight.w600)),
          ),
          Expanded(
              child: Text(text, style: TextStyle(fontSize: 12.5, color: color))),
        ],
      ),
    );

Widget _contact(IconData icon, String text, Color? color) => Padding(
      padding: const EdgeInsets.only(bottom: 4),
      child: Row(children: [
        Icon(icon, size: 15, color: kInterithmBlue),
        const SizedBox(width: 8),
        Flexible(
            child: SelectableText(text,
                style: TextStyle(fontSize: 12.5, color: color))),
      ]),
    );
