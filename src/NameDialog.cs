using System;
using System.Collections.Generic;
using System.Drawing;
using System.Windows.Forms;

/// <summary>Asks for the name of a gradient. The name may stay empty.</summary>
sealed class NameDialog : Form
{
    readonly TextBox box = new TextBox();

    public static bool Ask(IWin32Window owner, string current, List<int> colors, out string name)
    {
        using (NameDialog d = new NameDialog(current, colors))
        {
            bool ok = d.ShowDialog(owner) == DialogResult.OK;
            name = d.box.Text;
            return ok;
        }
    }

    NameDialog(string current, List<int> colors)
    {
        Text = Lang.T("gradient.name");
        AutoScaleMode = AutoScaleMode.None;
        Font = Theme.Text;
        BackColor = Theme.Back;
        ForeColor = Theme.Ink;
        FormBorderStyle = FormBorderStyle.FixedDialog;
        MaximizeBox = MinimizeBox = ShowInTaskbar = false;
        StartPosition = FormStartPosition.CenterParent;
        ClientSize = new Size(Theme.S(340), Theme.S(150));

        Chip sample = new Chip(colors, false);
        sample.Enabled = sample.TabStop = false;
        sample.SetBounds(Theme.S(20), Theme.S(18), Theme.S(300), Theme.S(24));
        Controls.Add(sample);

        box.SetBounds(Theme.S(20), Theme.S(54), Theme.S(300), Theme.S(28));
        box.Font = new Font("Segoe UI", 15f * Theme.Scale, GraphicsUnit.Pixel);
        box.BackColor = Theme.Card;
        box.ForeColor = Theme.Ink;
        box.BorderStyle = BorderStyle.FixedSingle;
        box.MaxLength = Settings.MaxName;
        box.AccessibleName = Text;
        box.Text = current;
        if (Lang.T("dir") == "rtl") box.RightToLeft = RightToLeft.Yes;
        Controls.Add(box);

        Button ok = Theme.MakeButton("OK"), cancel = Theme.MakeButton(Lang.T("cancel"));
        cancel.SetBounds(Theme.S(20), Theme.S(98), Theme.S(145), Theme.S(34));
        cancel.DialogResult = DialogResult.Cancel;
        ok.SetBounds(Theme.S(175), Theme.S(98), Theme.S(145), Theme.S(34));
        ok.BackColor = Theme.Accent;
        ok.DialogResult = DialogResult.OK;
        Controls.Add(ok);
        Controls.Add(cancel);
        AcceptButton = ok;
        CancelButton = cancel;
        ActiveControl = box;
    }

    protected override void OnHandleCreated(EventArgs e)
    {
        base.OnHandleCreated(e);
        Theme.DarkTitleBar(Handle);
    }
}
